//! Read-only DSX-Mods community catalog (Paliverse, https://github.com/Paliverse/DSX-Mods).
//! Catalog entry text, artwork and mods retain their respective owners/licences.
//! No installer, executable download, command execution, account or telemetry.
use serde_json::Value;
use std::{
    collections::{HashMap, HashSet, VecDeque},
    fs::{self, File, OpenOptions},
    io::{Cursor, Read, Write},
    path::{Path, PathBuf},
    sync::mpsc::{self, Receiver, SyncSender, TrySendError},
    time::{Duration, Instant, SystemTime},
};
const HOST: &str = "paliverse.github.io";
const BASE: &str = "/DSX-Mods/v1/";
const CATALOG_PATH: &str = "/DSX-Mods/v1/catalog.json";
pub const ATTRIBUTION_URL: &str = "https://github.com/Paliverse/DSX-Mods";
const CATALOG_LIMIT: usize = 2 * 1024 * 1024;
const COVER_LIMIT: usize = 256 * 1024; // upstream specifies 250 KB
const CACHE_DISK: u64 = 32 * 1024 * 1024;
const REFRESH_INTERVAL: Duration = Duration::from_secs(6 * 60 * 60);
const MAX_COVERS: usize = 16;
const LIMIT_ENTRIES: usize = 300;

#[derive(Clone, Debug, Default)]
pub struct ModEntry {
    pub id: String,
    pub title: String,
    pub author: String,
    pub summary: String,
    pub description: String,
    pub game: String,
    pub games: Vec<String>,
    pub source: String,
    pub link: String,
    pub source_link: String,
    pub cover_href: String,
    pub added: String,
    pub updated: String,
    pub requires: String,
    pub note: String,
    pub tags: Vec<String>,
    pub transports: Vec<String>,
    cover: Option<CoverKey>,
}
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
struct CoverKey {
    sha: String,
    width: u32,
    height: u32,
}
pub struct Cover {
    pub width: u32,
    pub height: u32,
    pub rgba: Vec<u8>,
}
#[derive(Default)]
struct Data {
    entries: Vec<ModEntry>,
    generated: String,
    serial: u64,
}
enum Job {
    Catalog { first: bool, force: bool },
    Cover(CoverKey),
}
enum Event {
    Cached(Data, Duration),
    Catalog(Result<Option<Data>, String>),
    Cover(CoverKey, Option<Cover>),
}
struct Worker {
    tx: SyncSender<Job>,
    rx: Receiver<Event>,
}
pub struct Catalog {
    pub entries: Vec<ModEntry>,
    pub loading: bool,
    pub error: Option<String>,
    pub cached: bool,
    pub generated: String,
    worker: Option<Worker>,
    last_attempt: Option<Instant>,
    seen_cache: bool,
    memory: HashMap<CoverKey, Cover>,
    lru: VecDeque<CoverKey>,
    pending: HashSet<CoverKey>,
    missed: HashSet<CoverKey>,
    smoke: bool,
}
impl Catalog {
    /// Creating the UI state alone does not perform any disk or network access.
    pub fn new(smoke: bool) -> Self {
        let mut me = Self {
            entries: Vec::new(),
            loading: false,
            error: None,
            cached: false,
            generated: String::new(),
            worker: None,
            last_attempt: None,
            seen_cache: false,
            memory: HashMap::new(),
            lru: VecDeque::new(),
            pending: HashSet::new(),
            missed: HashSet::new(),
            smoke,
        };
        if smoke {
            me.fixture();
        }
        me
    }
    /// Only call on navigation into the Mods page. A first open loads the last good cache
    /// (if present) and refreshes when it is six hours old; later openings respect the same interval.
    pub fn on_open(&mut self) {
        if self
            .last_attempt
            .is_none_or(|t| t.elapsed() >= REFRESH_INTERVAL)
        {
            self.request(false);
        }
    }
    /// Explicit user action. Never refresh while one is already in progress.
    pub fn refresh(&mut self) {
        self.request(true);
    }
    fn request(&mut self, force: bool) {
        if self.smoke || self.loading {
            return;
        }
        if self.worker.is_none() {
            let (job_tx, job_rx) = mpsc::sync_channel(3);
            let (ev_tx, ev_rx) = mpsc::sync_channel(8);
            match std::thread::Builder::new()
                .name("ks-mods-catalog".into())
                .spawn(move || worker(job_rx, ev_tx))
            {
                Ok(_) => {
                    self.worker = Some(Worker {
                        tx: job_tx,
                        rx: ev_rx,
                    })
                }
                Err(_) => {
                    self.error = Some("The catalog worker could not be started.".into());
                    return;
                }
            }
        }
        let first = !self.seen_cache;
        match self
            .worker
            .as_ref()
            .unwrap()
            .tx
            .try_send(Job::Catalog { first, force })
        {
            Ok(()) => {
                self.seen_cache = true;
                self.loading = true;
                self.error = None;
                self.last_attempt = Some(Instant::now());
                self.missed.clear();
            }
            Err(TrySendError::Full(_)) => {
                self.error = Some("Catalog requests are busy. Try again.".into());
            }
            Err(TrySendError::Disconnected(_)) => {
                self.worker = None;
                self.pending.clear();
                self.error = Some("The catalog worker stopped.".into());
            }
        }
    }
    /// Nonblocking. Drains at most a fixed number of events per frame.
    pub fn poll(&mut self) {
        for _ in 0..8 {
            let next = match self.worker.as_ref() {
                Some(w) => w.rx.try_recv(),
                None => break,
            };
            match next {
                Ok(Event::Cached(data, age)) => {
                    self.accept(data);
                    self.cached = true;
                    self.last_attempt = Instant::now().checked_sub(age);
                }
                Ok(Event::Catalog(result)) => {
                    self.loading = false;
                    match result {
                        Ok(Some(data)) => {
                            self.accept(data);
                            self.cached = false;
                            self.error = None;
                            self.last_attempt = Some(Instant::now());
                        }
                        Ok(None) => {
                            self.error = None;
                        }
                        Err(e) => {
                            self.error = Some(e);
                            self.last_attempt = Some(Instant::now());
                        }
                    }
                }
                Ok(Event::Cover(key, value)) => {
                    self.pending.remove(&key);
                    if let Some(c) = value {
                        if self.entries.iter().any(|e| e.cover.as_ref() == Some(&key)) {
                            self.insert(key, c);
                        }
                    } else {
                        self.missed.insert(key);
                    }
                }
                Err(mpsc::TryRecvError::Empty) => break,
                Err(mpsc::TryRecvError::Disconnected) => {
                    self.worker = None;
                    self.loading = false;
                    self.pending.clear();
                    self.error = Some("The catalog worker stopped.".into());
                    break;
                }
            }
        }
    }
    fn accept(&mut self, data: Data) {
        self.entries = data.entries;
        self.generated = data.generated;
        let keep: HashSet<_> = self
            .entries
            .iter()
            .filter_map(|e| e.cover.clone())
            .collect();
        self.memory.retain(|k, _| keep.contains(k));
        self.lru.retain(|k| keep.contains(k));
        self.missed.retain(|k| keep.contains(k));
    }
    fn touch(&mut self, key: &CoverKey) {
        self.lru.retain(|k| k != key);
        self.lru.push_back(key.clone());
    }
    fn insert(&mut self, key: CoverKey, c: Cover) {
        self.touch(&key);
        self.memory.insert(key, c);
        while self.memory.len() > MAX_COVERS {
            if let Some(old) = self.lru.pop_front() {
                self.memory.remove(&old);
            } else {
                break;
            }
        }
    }
    /// Only call for currently visible cards. Missing covers remain placeholders;
    /// at most two jobs in flight, bounded decoded LRU and one decoder at a time.
    pub fn cover(&mut self, id: &str) -> Option<&Cover> {
        let key = self.entries.iter().find(|e| e.id == id)?.cover.clone()?;
        if self.memory.contains_key(&key) {
            self.touch(&key);
            return self.memory.get(&key);
        }
        if !self.smoke
            && self.pending.len() < 2
            && !self.missed.contains(&key)
            && !self.pending.contains(&key)
        {
            if self
                .worker
                .as_ref()
                .is_some_and(|w| w.tx.try_send(Job::Cover(key.clone())).is_ok())
            {
                self.pending.insert(key);
            }
        }
        None
    }
    fn fixture(&mut self) {
        // All titles, descriptions and artwork are synthetic test fixtures, not copied catalog entries.
        let titles = [
            "Circuit Studio",
            "Signal Explorer",
            "Coastline Session",
            "Mountain Run",
            "Night Circuit",
            "Skyline Lab",
            "Echo Field",
            "Motion Studio",
        ];
        let colors = [
            [37, 47, 70],
            [49, 31, 52],
            [24, 58, 56],
            [47, 53, 36],
            [57, 28, 36],
            [34, 45, 62],
            [30, 49, 55],
            [61, 54, 39],
        ];
        for (i, title) in titles.into_iter().enumerate() {
            let key = CoverKey {
                sha: format!("fixture{i}"),
                width: 384,
                height: 216,
            };
            self.entries.push(ModEntry {
                id:format!("fixture-{i}"), title:title.into(), author:"Demo author".into(),
                summary:"Synthetic UI fixture — no game integration is installed.".into(),
                description:"Test card only. Community mod descriptions are fetched from the public catalog at runtime.".into(),
                game:format!("Demo game {}",i+1),games:vec![format!("Demo game {}",i+1)],source:"Demo".into(),
                link:ATTRIBUTION_URL.into(), source_link:String::new(),
                cover_href:if i==7{String::new()}else{format!("fixture://{i}")},
                added:format!("2026-12-{:02}",12+i),updated:format!("2026-12-{:02}",18+i),
                requires:if i%2==0{"3.2".into()}else{String::new()},
                note:if i%3==1{"Compatibility not verified.".into()}else{String::new()},
                tags:match i%4{0=>vec!["triggers".into(),"haptics".into(),"lights".into()],1=>vec!["triggers".into()],2=>vec!["haptics".into()],_=>vec!["lights".into()]},
                transports:vec![if i%2==0{"udp".into()}else{"pipe".into()}],
                cover:if i==7{None}else{Some(key.clone())},
            });
            if i != 7 {
                let mut rgba = vec![0u8; 384 * 216 * 4];
                for y in 0..216usize {
                    for x in 0..384usize {
                        let p = (y * 384 + x) * 4;
                        let wave = ((x * 13 + y * 7 + i * 201) % 521) as f32 / 521.;
                        let halo = (1.
                            - ((x as f32 - 224.) / 240.).powi(2)
                            - ((y as f32 - 106.) / 130.).powi(2))
                        .max(0.);
                        for c in 0..3 {
                            rgba[p + c] = colors[i][c] + (24. * halo + 4. * wave) as u8;
                        }
                        rgba[p + 3] = 255;
                    }
                }
                self.insert(
                    key,
                    Cover {
                        width: 384,
                        height: 216,
                        rgba,
                    },
                );
            }
        }
        self.generated = "2026-12-25T10:00:00Z".into();
    }
}
impl Default for Catalog {
    fn default() -> Self {
        Self::new(false)
    }
}

/// Browser destinations must be explicitly allowlisted based on actual DSX-Mods entries.
/// No URLs from the catalog are ever used as network origins by this application.
pub fn allowed_link(s: &str) -> bool {
    if s.len() > 2048 || !s.bytes().all(|b| b.is_ascii_graphic()) || s.contains('\\') {
        return false;
    }
    let Some(rest) = s.strip_prefix("https://") else {
        return false;
    };
    let authority = rest.split('/').next().unwrap_or("");
    if authority.is_empty() || authority.contains('@') || authority.contains(':') {
        return false;
    }
    matches!(
        authority.to_ascii_lowercase().as_str(),
        "github.com"
            | "nexusmods.com"
            | "www.nexusmods.com"
            | "beamng.com"
            | "www.beamng.com"
            | "store.steampowered.com"
            | "steamcommunity.com"
            | "moddb.com"
            | "www.moddb.com"
            | "gitlab.com"
            | "codeberg.org"
            | "race.elementfuture.com"
            | "mod.io"
            | "www.mod.io"
            | "paliverse.github.io"
    )
}
fn source_label(s: &str) -> String {
    if !allowed_link(s) {
        return String::new();
    }
    let host = s
        .trim_start_matches("https://")
        .split('/')
        .next()
        .unwrap_or("")
        .to_ascii_lowercase();
    match host.as_str() {
        "github.com" => "GitHub",
        "nexusmods.com" | "www.nexusmods.com" => "Nexus Mods",
        "beamng.com" | "www.beamng.com" => "BeamNG",
        "store.steampowered.com" | "steamcommunity.com" => "Steam",
        "moddb.com" | "www.moddb.com" => "ModDB",
        "gitlab.com" => "GitLab",
        "codeberg.org" => "Codeberg",
        "race.elementfuture.com" => "Element Future",
        "mod.io" | "www.mod.io" => "mod.io",
        "paliverse.github.io" => "DSX-Mods",
        _ => "",
    }
    .into()
}
fn text_field(v: &Value, max: usize, multiline: bool) -> String {
    let s = v.as_str().unwrap_or("").trim();
    // Strip controls and bidi overrides from untrusted displayed text; plain text only.
    s.chars()
        .filter(|&c| {
            (if multiline {
                !c.is_control() || matches!(c, '\n' | '\t')
            } else {
                !c.is_control()
            }) && !matches!(c,'\u{202a}'..='\u{202e}'|'\u{2066}'..='\u{2069}')
        })
        .take(max)
        .collect()
}
fn valid_id(s: &str) -> bool {
    !s.is_empty()
        && s.len() <= 100
        && s.bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_'))
}
fn valid_hash(s: &str) -> bool {
    s.len() == 64
        && s.bytes()
            .all(|b| b.is_ascii_digit() || matches!(b, b'a'..=b'f'))
}
fn date(v: &Value) -> String {
    let s = v.as_str().unwrap_or("");
    if s.len() == 10
        && s.bytes().enumerate().all(|(i, c)| {
            if i == 4 || i == 7 {
                c == b'-'
            } else {
                c.is_ascii_digit()
            }
        })
        && s[5..7].parse::<u8>().is_ok_and(|x| (1..=12).contains(&x))
        && s[8..10].parse::<u8>().is_ok_and(|x| (1..=31).contains(&x))
    {
        s.into()
    } else {
        String::new()
    }
}
fn allow_list(v: &Value, allow: &[&str]) -> Vec<String> {
    allow
        .iter()
        .filter(|&&s| {
            v.as_array()
                .is_some_and(|a| a.iter().any(|x| x.as_str() == Some(s)))
        })
        .map(|s| (*s).to_owned())
        .collect()
}
fn parse_cover(v: &Value) -> Option<CoverKey> {
    let sha = v["sha256"].as_str()?;
    if !valid_hash(sha) || v["path"].as_str()? != format!("covers/{sha}.jpg") {
        return None;
    }
    let width = u32::try_from(v["width"].as_u64()?).ok()?;
    let height = u32::try_from(v["height"].as_u64()?).ok()?;
    if width != 1280 || height != 720 {
        return None;
    }
    Some(CoverKey {
        sha: sha.into(),
        width,
        height,
    })
}
fn parse(data: &[u8]) -> Result<Data, String> {
    if data.len() > CATALOG_LIMIT {
        return Err("The catalog response is too large.".into());
    }
    let v: Value = serde_json::from_slice(data).map_err(|_| "Invalid catalog JSON.")?;
    if v["schema"].as_u64() != Some(1) {
        return Err("Unknown catalog schema.".into());
    }
    let serial = v["serial"].as_u64().ok_or("Invalid catalog serial.")?;
    let mut generated = text_field(&v["generated"], 64, false);
    if generated.len() > 64 {
        generated.clear();
    }
    let entries = v["mods"]
        .as_array()
        .filter(|e| e.len() <= LIMIT_ENTRIES)
        .ok_or("Invalid catalog entry list.")?;
    let mut ids = HashSet::new();
    let mut out = Vec::with_capacity(entries.len());
    for item in entries {
        let id = item["id"]
            .as_str()
            .filter(|s| valid_id(s))
            .ok_or("Invalid catalog entry.")?;
        if !ids.insert(id.to_owned()) {
            return Err("Duplicate catalog mod ID.".into());
        }
        match item["status"].as_str() {
            Some("listed") => {}
            Some("deprecated") => continue,
            _ => return Err("Invalid catalog entry.".into()),
        }
        let title = text_field(&item["name"], 180, false);
        let author = text_field(&item["author"]["name"], 160, false);
        if title.is_empty() || author.is_empty() {
            return Err("Invalid catalog entry.".into());
        }
        let game = item["games"]
            .as_array()
            .and_then(|a| a.first())
            .map(|g| text_field(&g["name"], 180, false))
            .unwrap_or_default();
        let mut games = Vec::<String>::new();
        if let Some(items) = item["games"].as_array() {
            for g in items.iter().take(10) {
                let mut add = |name: String| {
                    if !name.is_empty()
                        && !games
                            .iter()
                            .any(|s| s.to_lowercase() == name.to_lowercase())
                    {
                        games.push(name);
                    }
                };
                add(text_field(&g["name"], 100, false));
                if let Some(aliases) = g["aliases"].as_array() {
                    for a in aliases.iter().take(10) {
                        add(text_field(a, 100, false));
                    }
                }
            }
        }
        let url = |k: &str| {
            item["links"][k]
                .as_str()
                .filter(|s| allowed_link(s))
                .unwrap_or("")
                .to_owned()
        };
        let home = url("home");
        let source = url("source");
        let link = if !home.is_empty() {
            home
        } else {
            source.clone()
        };
        let source_link = if source != link {
            source
        } else {
            String::new()
        };
        let cover = parse_cover(&item["cover"]);
        let cover_href = cover
            .as_ref()
            .map(|c| format!("https://{HOST}{BASE}covers/{}.jpg", c.sha))
            .unwrap_or_default();
        out.push(ModEntry {
            id: id.to_owned(),
            title,
            author,
            game,
            games,
            source: source_label(&link),
            link,
            source_link,
            cover_href,
            cover,
            summary: text_field(&item["summary"], 500, true),
            description: text_field(&item["description"], 12000, true),
            added: date(&item["added"]),
            updated: date(&item["updated"]),
            requires: text_field(&item["requires"]["dsx"], 64, false),
            note: text_field(&item["note"], 2000, true),
            tags: allow_list(
                &item["features"],
                &["triggers", "haptics", "lights", "rumble", "audio", "remap"],
            ),
            transports: allow_list(&item["transports"], &["udp", "pipe", "virtual-dualsense"]),
        });
    }
    Ok(Data {
        entries: out,
        generated,
        serial,
    })
}
fn worker(rx: Receiver<Job>, tx: SyncSender<Event>) {
    let cache = cache_dir();
    let mut serial = None;
    while let Ok(job) = rx.recv() {
        match job {
            Job::Catalog { first, force } => {
                let mut skip = false;
                if first {
                    if let Some((d, age)) = cache.as_ref().and_then(|p| read_catalog(p)) {
                        serial = Some(d.serial);
                        skip = !force && age < REFRESH_INTERVAL;
                        if tx.send(Event::Cached(d, age)).is_err() {
                            break;
                        }
                    }
                }
                let result = if skip {
                    Ok(None)
                } else {
                    fetch(CATALOG_PATH, CATALOG_LIMIT).and_then(|bytes| {
                        let d = parse(&bytes)?;
                        // Do not replace a newer validated snapshot with an older version.
                        if serial.is_some_and(|s| d.serial < s) {
                            return Err(
                                "The catalog version is older than the cached version.".into()
                            );
                        }
                        serial = Some(d.serial);
                        if let Some(p) = cache.as_ref() {
                            let _ = atomic_write(p, "catalog.json", &bytes);
                        }
                        Ok(Some(d))
                    })
                };
                if tx.send(Event::Catalog(result)).is_err() {
                    break;
                }
            }
            Job::Cover(key) => {
                let c = load_cover(cache.as_deref(), &key);
                if tx.send(Event::Cover(key, c)).is_err() {
                    break;
                }
            }
        }
    }
}
fn cache_dir() -> Option<PathBuf> {
    let root = PathBuf::from(std::env::var_os("LOCALAPPDATA")?);
    if !root.is_absolute() {
        return None;
    }
    let app = root.join("KuroSense");
    // Never follow a substituted cache directory through a reparse point.
    fs::create_dir_all(&app).ok()?;
    if !ordinary_dir(&app) {
        return None;
    }
    let out = app.join("mods-catalog-v1");
    fs::create_dir_all(&out).ok()?;
    ordinary_dir(&out).then_some(out)
}
fn ordinary_dir(p: &Path) -> bool {
    fs::symlink_metadata(p)
        .ok()
        .is_some_and(|m| m.is_dir() && !reparse(&m))
}
fn reparse(m: &fs::Metadata) -> bool {
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        m.file_attributes() & 0x400 != 0
    }
    #[cfg(not(windows))]
    {
        m.file_type().is_symlink()
    }
}
fn read_bounded(p: &Path, limit: usize) -> Option<(Vec<u8>, fs::Metadata)> {
    let m = fs::symlink_metadata(p).ok()?;
    if !m.is_file() || reparse(&m) || m.len() > limit as u64 {
        return None;
    }
    let f = File::open(p).ok()?;
    let mut b = Vec::with_capacity(m.len() as usize);
    f.take(limit as u64 + 1).read_to_end(&mut b).ok()?;
    (b.len() <= limit).then_some((b, m))
}
fn read_catalog(cache: &Path) -> Option<(Data, Duration)> {
    let (bytes, m) = read_bounded(&cache.join("catalog.json"), CATALOG_LIMIT)?;
    let elapsed = m
        .modified()
        .ok()
        .and_then(|t| SystemTime::now().duration_since(t).ok())
        .unwrap_or(REFRESH_INTERVAL);
    Some((parse(&bytes).ok()?, elapsed))
}
fn atomic_write(dir: &Path, name: &str, b: &[u8]) -> std::io::Result<()> {
    use std::io::{Error, ErrorKind};
    if !ordinary_dir(dir)
        || !(name == "catalog.json" || name.strip_suffix(".jpg").is_some_and(valid_hash))
    {
        return Err(Error::new(
            ErrorKind::InvalidInput,
            "Invalid cache destination",
        ));
    }
    let dest = dir.join(name);
    if fs::symlink_metadata(&dest)
        .ok()
        .is_some_and(|m| !m.is_file() || reparse(&m))
    {
        return Err(Error::new(
            ErrorKind::InvalidInput,
            "Unsafe cache destination",
        ));
    }
    let nonce = SystemTime::now()
        .duration_since(SystemTime::UNIX_EPOCH)
        .unwrap_or_default()
        .as_nanos();
    let temp = dir.join(format!(".ks-{}-{nonce}.tmp", std::process::id()));
    let mut f = OpenOptions::new()
        .create_new(true)
        .write(true)
        .open(&temp)?;
    let result = f.write_all(b).and_then(|_| f.sync_all());
    drop(f);
    let result = result.and_then(|_| replace_file(&temp, &dest));
    if result.is_err() {
        let _ = fs::remove_file(&temp);
    }
    result
}
#[cfg(windows)]
fn replace_file(src: &Path, dst: &Path) -> std::io::Result<()> {
    use std::os::windows::ffi::OsStrExt;
    use windows_sys::Win32::Storage::FileSystem::{
        MoveFileExW, MOVEFILE_REPLACE_EXISTING, MOVEFILE_WRITE_THROUGH,
    };
    let wide = |p: &Path| {
        p.as_os_str()
            .encode_wide()
            .chain(Some(0))
            .collect::<Vec<_>>()
    };
    if unsafe {
        MoveFileExW(
            wide(src).as_ptr(),
            wide(dst).as_ptr(),
            MOVEFILE_REPLACE_EXISTING | MOVEFILE_WRITE_THROUGH,
        )
    } == 0
    {
        Err(std::io::Error::last_os_error())
    } else {
        Ok(())
    }
}
#[cfg(not(windows))]
fn replace_file(src: &Path, dst: &Path) -> std::io::Result<()> {
    fs::rename(src, dst)
}
fn load_cover(cache: Option<&Path>, key: &CoverKey) -> Option<Cover> {
    if !valid_hash(&key.sha) {
        return None;
    }
    let name = format!("{}.jpg", key.sha);
    if let Some(d) = cache {
        if let Some((bytes, _)) = read_bounded(&d.join(&name), COVER_LIMIT) {
            if let Some(c) = decode(&bytes, key) {
                return Some(c);
            }
        }
    }
    let bytes = fetch(&format!("{BASE}covers/{name}"), COVER_LIMIT).ok()?;
    let out = decode(&bytes, key)?;
    if let Some(d) = cache {
        if ordinary_dir(d) && prune_covers(d, bytes.len() as u64, &name) {
            let _ = atomic_write(d, &name, &bytes);
        }
    }
    Some(out)
}
fn prune_covers(d: &Path, needed: u64, name: &str) -> bool {
    // Only paths produced by our own content-addressed JPEG cache are eligible.
    let Ok(rd) = fs::read_dir(d) else {
        return false;
    };
    let mut old = Vec::new();
    let mut total = 0u64;
    for e in rd.take(512).flatten() {
        let n = e.file_name();
        let Some(n) = n.to_str() else { continue };
        if n == name || !n.strip_suffix(".jpg").is_some_and(valid_hash) {
            continue;
        }
        let Ok(m) = fs::symlink_metadata(e.path()) else {
            continue;
        };
        if !m.is_file() || reparse(&m) {
            continue;
        }
        total = total.saturating_add(m.len());
        old.push((
            m.modified().unwrap_or(SystemTime::UNIX_EPOCH),
            m.len(),
            e.path(),
        ));
    }
    old.sort_by_key(|(t, _, _)| *t);
    for (_, len, path) in old {
        if total.saturating_add(needed) <= CACHE_DISK {
            break;
        }
        if path.parent() == Some(d) && fs::remove_file(path).is_ok() {
            total = total.saturating_sub(len);
        }
    }
    total.saturating_add(needed) <= CACHE_DISK
}
fn decode(bytes: &[u8], key: &CoverKey) -> Option<Cover> {
    if bytes.len() > COVER_LIMIT
        || !bytes.starts_with(&[0xff, 0xd8])
        || sha256(bytes).as_deref() != Some(key.sha.as_str())
    {
        return None;
    }
    let mut reader = image::ImageReader::with_format(Cursor::new(bytes), image::ImageFormat::Jpeg);
    let mut limits = image::Limits::default();
    limits.max_image_width = Some(1920);
    limits.max_image_height = Some(1080);
    limits.max_alloc = Some(24 * 1024 * 1024);
    reader.limits(limits);
    // Verify dimensions before decode; limits apply to the actual JPEG headers as well.
    let dimensions = image::ImageReader::with_format(Cursor::new(bytes), image::ImageFormat::Jpeg)
        .into_dimensions()
        .ok()?;
    if dimensions != (key.width, key.height) || dimensions.0 > 1920 || dimensions.1 > 1080 {
        return None;
    }
    let im = reader.decode().ok()?.thumbnail(384, 216).to_rgba8();
    Some(Cover {
        width: im.width(),
        height: im.height(),
        rgba: im.into_raw(),
    })
}
#[cfg(windows)]
fn sha256(b: &[u8]) -> Option<String> {
    use std::ptr::null;
    use windows_sys::Win32::Security::Cryptography::*;
    let mut alg = std::ptr::null_mut();
    if b.len() > u32::MAX as usize
        || unsafe { BCryptOpenAlgorithmProvider(&mut alg, BCRYPT_SHA256_ALGORITHM, null(), 0) } < 0
    {
        return None;
    }
    let mut out = [0u8; 32];
    let status = unsafe {
        let s = BCryptHash(
            alg,
            null(),
            0,
            b.as_ptr(),
            b.len() as u32,
            out.as_mut_ptr(),
            out.len() as u32,
        );
        BCryptCloseAlgorithmProvider(alg, 0);
        s
    };
    (status >= 0).then(|| out.iter().map(|x| format!("{x:02x}")).collect())
}
#[cfg(not(windows))]
fn sha256(_: &[u8]) -> Option<String> {
    None
}
#[cfg(windows)]
fn fetch(path: &str, limit: usize) -> Result<Vec<u8>, String> {
    use std::{
        ffi::c_void,
        ptr::{null, null_mut},
    };
    use windows_sys::Win32::Networking::WinHttp::*;
    // Only a hardcoded catalog path or a validated same-host content-addressed JPEG.
    let is_cover = path
        .strip_prefix("/DSX-Mods/v1/covers/")
        .and_then(|p| p.strip_suffix(".jpg"))
        .is_some_and(valid_hash);
    if !(path == CATALOG_PATH || is_cover) {
        return Err("Rejected catalog address.".into());
    }
    let wide = |s: &str| s.encode_utf16().chain(Some(0)).collect::<Vec<_>>();
    struct H(*mut c_void);
    impl Drop for H {
        fn drop(&mut self) {
            unsafe {
                WinHttpCloseHandle(self.0);
            }
        }
    }
    let handle = |h: *mut c_void| {
        if h.is_null() {
            Err(format!(
                "Catalog network error: {}",
                std::io::Error::last_os_error()
            ))
        } else {
            Ok(H(h))
        }
    };
    let checked = |ok: i32| {
        if ok == 0 {
            Err(format!(
                "Catalog network error: {}",
                std::io::Error::last_os_error()
            ))
        } else {
            Ok(())
        }
    };
    let start = Instant::now();
    unsafe {
        let session = handle(WinHttpOpen(
            wide("KuroSense ModsCatalog").as_ptr(),
            WINHTTP_ACCESS_TYPE_AUTOMATIC_PROXY,
            null(),
            null(),
            0,
        ))?;
        checked(WinHttpSetTimeouts(session.0, 5000, 5000, 6000, 5000))?;
        // Secure defaults flag implies asynchronous WinHTTP; explicitly set modern TLS
        // on our synchronous worker instead. Normal Windows certificate validation remains enabled.
        let modern = WINHTTP_FLAG_SECURE_PROTOCOL_TLS1_2 | WINHTTP_FLAG_SECURE_PROTOCOL_TLS1_3;
        if WinHttpSetOption(
            session.0,
            WINHTTP_OPTION_SECURE_PROTOCOLS,
            (&modern as *const u32).cast(),
            4,
        ) == 0
        {
            checked(WinHttpSetOption(
                session.0,
                WINHTTP_OPTION_SECURE_PROTOCOLS,
                (&WINHTTP_FLAG_SECURE_PROTOCOL_TLS1_2 as *const u32).cast(),
                4,
            ))?;
        }
        let conn = handle(WinHttpConnect(session.0, wide(HOST).as_ptr(), 443, 0))?;
        let request = handle(WinHttpOpenRequest(
            conn.0,
            wide("GET").as_ptr(),
            wide(path).as_ptr(),
            null(),
            null(),
            null(),
            WINHTTP_FLAG_SECURE,
        ))?;
        let flags =
            WINHTTP_DISABLE_REDIRECTS | WINHTTP_DISABLE_COOKIES | WINHTTP_DISABLE_AUTHENTICATION;
        checked(WinHttpSetOption(
            request.0,
            WINHTTP_OPTION_DISABLE_FEATURE,
            (&flags as *const u32).cast(),
            4,
        ))?;
        let max_headers: u32 = 32 * 1024;
        checked(WinHttpSetOption(
            request.0,
            WINHTTP_OPTION_MAX_RESPONSE_HEADER_SIZE,
            (&max_headers as *const u32).cast(),
            4,
        ))?;
        let headers = wide(if is_cover {
            "Accept: image/jpeg\r\nAccept-Encoding: identity\r\n"
        } else {
            "Accept: application/json\r\nAccept-Encoding: identity\r\n"
        });
        checked(WinHttpSendRequest(
            request.0,
            headers.as_ptr(),
            (headers.len() - 1) as u32,
            null(),
            0,
            0,
            0,
        ))?;
        checked(WinHttpReceiveResponse(request.0, null_mut()))?;
        let mut status = 0u32;
        let mut size = 4;
        checked(WinHttpQueryHeaders(
            request.0,
            WINHTTP_QUERY_STATUS_CODE | WINHTTP_QUERY_FLAG_NUMBER,
            null(),
            (&mut status as *mut u32).cast(),
            &mut size,
            null_mut(),
        ))?;
        if status != 200 {
            return Err(format!(
                "Catalog HTTP {status} (redirects are not followed)."
            ));
        }
        let mut len = 0u64;
        let mut sz = 8;
        if WinHttpQueryHeaders(
            request.0,
            WINHTTP_QUERY_CONTENT_LENGTH | WINHTTP_QUERY_FLAG_NUMBER64,
            null(),
            (&mut len as *mut u64).cast(),
            &mut sz,
            null_mut(),
        ) != 0
            && len > limit as u64
        {
            return Err("The catalog response is too large.".into());
        }
        let mut out = Vec::new();
        let mut chunk = [0u8; 8192];
        loop {
            if start.elapsed() > Duration::from_secs(20) {
                return Err("The catalog request timed out.".into());
            }
            let remain = (limit + 1).saturating_sub(out.len()).min(chunk.len());
            if remain == 0 {
                return Err("The catalog response is too large.".into());
            }
            let mut n = 0;
            checked(WinHttpReadData(
                request.0,
                chunk.as_mut_ptr().cast(),
                remain as u32,
                &mut n,
            ))?;
            if n == 0 {
                break;
            }
            if n as usize > remain {
                return Err("Invalid catalog network response.".into());
            }
            out.extend_from_slice(&chunk[..n as usize]);
            if out.len() > limit {
                return Err("The catalog response is too large.".into());
            }
        }
        Ok(out)
    }
}
#[cfg(not(windows))]
fn fetch(_: &str, _: usize) -> Result<Vec<u8>, String> {
    Err("Catalog network access requires Windows.".into())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn blocks_bad_links_and_non_catalog_http_origins() {
        for url in [
            "http://github.com/org/repo",
            "https://github.com.evil.org/a",
            "https://github.com@evil.org/repo",
            "https://github.com:443/a",
            "https://github.com\\@host/a",
            "https://github.com/a\n",
            "file:///C:/App/file.exe",
            "https://bad.test/mod",
        ] {
            assert!(!allowed_link(url), "{url}");
        }
        assert!(allowed_link(ATTRIBUTION_URL));
        assert!(allowed_link("https://www.nexusmods.com/game/mods/1"));
        assert!(fetch("/wrong", 32).is_err());
    }
    #[test]
    fn catalog_schema_sanitizes_unsupported_paths_and_links() {
        let hash = "a".repeat(64);
        let mut fixture = serde_json::json!({"schema":1,"serial":2,"generated":"2026-12-25","mods":[{"id":"demo","status":"listed","name":"Test","author":{"name":"Creator"},"games":[{"name":"Sample","aliases":["Alias"]},{"name":"Second"}],"summary":"Plain text","description":"Line A\nLine B","links":{"home":"https://github.com/owner/name","source":"https://github.com.evil.org/a"},"features":["triggers","unknown"],"transports":["udp"],"added":"2026-12-25","updated":"bad","requires":{"dsx":"3.2"},"cover":{"path":format!("covers/{hash}.jpg"),"width":1280,"height":720,"sha256":hash}}]});
        let e = &parse(&serde_json::to_vec(&fixture).unwrap())
            .unwrap()
            .entries[0];
        assert_eq!(e.title, "Test");
        assert_eq!(e.games, vec!["Sample", "Alias", "Second"]);
        assert_eq!(e.source, "GitHub");
        assert!(e.source_link.is_empty());
        assert_eq!(e.tags, vec!["triggers"]);
        assert!(e.cover.is_some());
        assert!(e.updated.is_empty());
        assert_eq!(e.requires, "3.2");
        fixture["mods"][0]["cover"]["path"] = Value::from("../../outside.jpg");
        assert!(parse(&serde_json::to_vec(&fixture).unwrap())
            .unwrap()
            .entries[0]
            .cover
            .is_none());
        fixture["mods"][0]["status"] = Value::from("deprecated");
        assert!(parse(&serde_json::to_vec(&fixture).unwrap())
            .unwrap()
            .entries
            .is_empty());
        fixture["schema"] = Value::from(3);
        assert!(parse(&serde_json::to_vec(&fixture).unwrap()).is_err());
    }
    #[test]
    fn smoke_never_starts_worker() {
        let mut c = Catalog::new(true);
        c.on_open();
        c.refresh();
        c.poll();
        assert!(c.worker.is_none() && !c.loading);
        assert_eq!(c.entries.len(), 8);
        assert_eq!(c.cover("fixture-0").unwrap().rgba.len(), 384 * 216 * 4);
        assert!(c.cover("fixture-7").is_none());
    }
    #[cfg(windows)]
    #[test]
    fn cng_and_codec_verified_content() {
        assert_eq!(
            sha256(b"abc").as_deref(),
            Some("ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad")
        );
        let mut b = vec![];
        let src = image::RgbImage::from_pixel(48, 27, image::Rgb([12, 44, 67]));
        image::codecs::jpeg::JpegEncoder::new(&mut b)
            .encode_image(&src)
            .unwrap();
        let key = CoverKey {
            sha: sha256(&b).unwrap(),
            width: 48,
            height: 27,
        };
        assert!(decode(&b, &key).is_some());
        let mut other = key.clone();
        other.width = 1920;
        assert!(decode(&b, &other).is_none());
        b.push(0);
        assert!(decode(&b, &key).is_none());
    }
    #[cfg(windows)]
    #[test]
    #[ignore = "Read-only public catalog network test; opt in explicitly."]
    fn public_http_catalog_and_cover() {
        let d = parse(&fetch(CATALOG_PATH, CATALOG_LIMIT).unwrap()).unwrap();
        assert!(!d.entries.is_empty());
        let k = d.entries.iter().find_map(|e| e.cover.as_ref()).unwrap();
        let c = load_cover(None, k).expect("SHA verified cover");
        assert_eq!((c.width, c.height), (384, 216));
        println!(
            "validated {} entries ({} covers) and one SHA-256 checked JPEG {}x{}",
            d.entries.len(),
            d.entries.iter().filter(|e| e.cover.is_some()).count(),
            k.width,
            k.height
        );
    }
}
