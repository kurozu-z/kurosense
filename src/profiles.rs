use serde_json::{json, Value};
use std::{
    collections::{BTreeMap, BTreeSet},
    fs::{self, OpenOptions},
    io::{self, Write},
    path::Path,
    sync::{atomic::{AtomicU64, Ordering}, mpsc, Arc, Mutex},
    thread,
    time::Duration,
};

const STORE_VERSION: u64 = 1;
const MAX_PROFILES: usize = 64;
const MAX_GAMES: usize = 32;
const MAX_DEVICES: usize = 64;
const MAX_FILE: u64 = 2 * 1024 * 1024;
const DEFAULT_ID: &str = "default";

// Writes go to a unique same-directory file. A failed write or replace never truncates
// the previous settings. No write on load; the caller must explicitly save.
pub(crate) fn write_atomic_json(path: &Path, value: &Value) -> Result<(), String> {
    static NEXT: AtomicU64 = AtomicU64::new(0);
    let bytes = serde_json::to_vec_pretty(value).map_err(|e| e.to_string())?;
    if bytes.len() as u64 > MAX_FILE { return Err("Файл настроек слишком велик.".into()); }
    let parent = path.parent().ok_or("Некорректный путь настроек.")?;
    fs::create_dir_all(parent).map_err(|e| e.to_string())?;
    let name = path.file_name().and_then(|n| n.to_str()).ok_or("Некорректное имя файла.")?;
    let temp = parent.join(format!(".{name}.{}.{}.tmp", std::process::id(), NEXT.fetch_add(1, Ordering::Relaxed)));
    let mut file = OpenOptions::new().create_new(true).write(true).open(&temp).map_err(|e| e.to_string())?;
    let result = file.write_all(&bytes).and_then(|_| file.sync_all());
    drop(file);
    let result = result.and_then(|_| fs::rename(&temp, path));
    if result.is_err() { let _ = fs::remove_file(&temp); }
    result.map_err(|e| e.to_string())
}

pub(crate) fn read_json(path: &Path) -> Result<Option<Value>, String> {
    match fs::metadata(path) {
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(None),
        Err(e) => return Err(e.to_string()),
        Ok(m) if !m.is_file() || m.len() > MAX_FILE => return Err("Некорректный файл настроек.".into()),
        Ok(_) => {}
    }
    let bytes = fs::read(path).map_err(|e| e.to_string())?;
    if bytes.len() as u64 > MAX_FILE { return Err("Файл настроек слишком велик.".into()); }
    serde_json::from_slice(&bytes).map(Some).map_err(|e| e.to_string())
}

fn valid_text(s: &str, max: usize) -> bool {
    !s.is_empty() && s.chars().count() <= max && !s.chars().any(char::is_control)
}
fn valid_id(s: &str) -> bool {
    !s.is_empty() && s.len() <= 64 && s.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-')
}
fn valid_device(s: &str) -> bool {
    s.strip_prefix("ds5-").or_else(||s.strip_prefix("edge-")).is_some_and(|hex|
        hex.len()==12 && hex.bytes().all(|c|c.is_ascii_digit()||matches!(c,b'a'..=b'f')))
}
fn settings_object(v: Value) -> Result<Value, String> {
    if !v.is_object() || serde_json::to_vec(&v).map_err(|e| e.to_string())?.len() > 48 * 1024 {
        return Err("Некорректные или слишком большие параметры профиля.".into());
    }
    // Treat settings as inert structured data; each feature validates its own fields before
    // applying them. No command lines, executable launches, or transport state are executed here.
    Ok(v)
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Profile {
    pub id: String,
    pub name: String,
    pub settings: Value,
    pub games: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProfileStore {
    profiles: Vec<Profile>,
    manual: String,
    devices: BTreeMap<String, String>,
    next_id: u64,
    pub auto_switch: bool,
}
impl Default for ProfileStore {
    fn default() -> Self { Self::new(json!({})) }
}
impl ProfileStore {
    pub fn new(settings: Value) -> Self {
        Self {
            profiles: vec![Profile {
                id: DEFAULT_ID.into(), name: "По умолчанию".into(),
                settings: settings_object(settings).unwrap_or_else(|_| json!({})),
                games: vec![],
            }],
            manual: DEFAULT_ID.into(), devices: BTreeMap::new(), next_id: 1,
            auto_switch: false,
        }
    }
    pub fn load(root: &Path) -> Result<Self, String> {
        if let Some(v) = read_json(&root.join("named-profiles.json"))? { return Self::parse(&v); }
        // Legacy single-profile preferences are a draft, not permission to enable hardware.
        let legacy = read_json(&root.join("profiles.json"))?.unwrap_or_else(|| json!({}));
        Ok(Self::new(legacy))
    }
    pub fn save(&self, root: &Path) -> Result<(), String> {
        let v = self.json();
        // Validate mutation of public auto_switch and schema before replacing disk content.
        Self::parse(&v)?;
        write_atomic_json(&root.join("named-profiles.json"), &v)
    }
    fn json(&self) -> Value {
        json!({
            "version":STORE_VERSION, "manual":self.manual, "devices":self.devices,
            "nextId":self.next_id, "autoSwitch":self.auto_switch,
            "profiles":self.profiles.iter().map(|p|json!({
                "id":p.id,"name":p.name,"settings":p.settings,"games":p.games
            })).collect::<Vec<_>>()
        })
    }
    fn parse(v: &Value) -> Result<Self, String> {
        let invalid = || "Некорректный или неподдерживаемый формат именованных профилей.".to_owned();
        if v["version"].as_u64() != Some(STORE_VERSION) { return Err(invalid()); }
        let profiles = v["profiles"].as_array().filter(|a| !a.is_empty() && a.len() <= MAX_PROFILES)
            .ok_or_else(invalid)?;
        let mut keys = BTreeSet::new();
        let mut names = BTreeSet::new();
        let mut games = BTreeSet::new();
        let mut out = Vec::new();
        for p in profiles {
            let id = p["id"].as_str().filter(|s| valid_id(s)).ok_or_else(invalid)?;
            let name = p["name"].as_str().filter(|s| valid_text(s,64) && s.trim() == *s).ok_or_else(invalid)?;
            if !keys.insert(id.to_owned()) || !names.insert(name.to_lowercase()) { return Err(invalid()); }
            let settings = settings_object(p["settings"].clone())?;
            let mut bindings = Vec::new();
            for path in p["games"].as_array().filter(|a| a.len() <= MAX_GAMES).ok_or_else(invalid)? {
                let key = normalize_game_path(path.as_str().ok_or_else(invalid)?)?;
                if !games.insert(key.clone()) { return Err(invalid()); }
                bindings.push(key);
            }
            out.push(Profile{id:id.into(),name:name.into(),settings,games:bindings});
        }
        if !keys.contains(DEFAULT_ID) { return Err(invalid()); }
        let manual = v["manual"].as_str().filter(|s| keys.contains(*s)).ok_or_else(invalid)?.to_owned();
        let mut devices = BTreeMap::new();
        for (device,id) in v["devices"].as_object().filter(|m| m.len() <= MAX_DEVICES).ok_or_else(invalid)? {
            if !valid_device(device) { return Err(invalid()); }
            let id = id.as_str().filter(|s| keys.contains(*s)).ok_or_else(invalid)?;
            devices.insert(device.clone(),id.to_owned());
        }
        let next_id = v["nextId"].as_u64().filter(|n| *n > 0).ok_or_else(invalid)?;
        let auto_switch = v["autoSwitch"].as_bool().ok_or_else(invalid)?;
        Ok(Self { profiles:out, manual,devices,next_id,auto_switch })
    }
    pub fn profiles(&self) -> &[Profile] { &self.profiles }
    pub fn get(&self, id: &str) -> Option<&Profile> { self.profiles.iter().find(|p|p.id==id) }
    fn get_mut(&mut self,id:&str) -> Result<&mut Profile,String> {
        self.profiles.iter_mut().find(|p|p.id==id).ok_or("Профиль не найден.".into())
    }
    fn valid_name(&self,name:&str,except:Option<&str>) -> Result<String,String> {
        let name=name.trim();
        if !valid_text(name,64) { return Err("Укажи имя профиля (1–64 символа).".into()); }
        if self.profiles.iter().any(|p|except != Some(&p.id) && p.name.to_lowercase()==name.to_lowercase()) {
            return Err("Профиль с таким именем уже существует.".into());
        }
        Ok(name.into())
    }
    pub fn create(&mut self,name:&str,settings:Value) -> Result<String,String> {
        if self.profiles.len()>=MAX_PROFILES { return Err("Достигнут лимит профилей.".into()); }
        let name=self.valid_name(name,None)?;
        let settings=settings_object(settings)?;
        let id=loop {
            let id=format!("profile-{}",self.next_id);
            self.next_id=self.next_id.checked_add(1).ok_or("Исчерпаны идентификаторы профилей.")?;
            if self.get(&id).is_none() {break id;}
        };
        self.profiles.push(Profile{id:id.clone(),name,settings,games:vec![]});
        Ok(id)
    }
    pub fn rename(&mut self,id:&str,name:&str) -> Result<(),String> {
        let name=self.valid_name(name,Some(id))?;
        self.get_mut(id)?.name=name;
        Ok(())
    }
    pub fn update(&mut self,id:&str,settings:Value) -> Result<(),String> {
        self.get_mut(id)?.settings=settings_object(settings)?;
        Ok(())
    }
    pub fn delete(&mut self,id:&str) -> Result<(),String> {
        if id==DEFAULT_ID {return Err("Исходный профиль нельзя удалить.".into());}
        let i=self.profiles.iter().position(|p|p.id==id).ok_or("Профиль не найден.")?;
        self.profiles.remove(i);
        if self.manual==id {self.manual=DEFAULT_ID.into();}
        self.devices.retain(|_,v|v!=id);
        Ok(())
    }
    pub fn bind_game(&mut self,id:&str,path:&Path) -> Result<(),String> {
        if !path.is_absolute() {return Err("Выбери полный путь к EXE игры.".into());}
        let path=fs::canonicalize(path).map_err(|e|format!("Не удалось открыть указанный EXE: {e}"))?;
        if !path.is_file() {return Err("Выбери существующий EXE-файл игры.".into());}
        let key=normalize_game_path(path.to_str().ok_or("Путь EXE содержит неподдерживаемое имя.")?)?;
        self.bind_normalized(id,key)
    }
    fn bind_normalized(&mut self,id:&str,key:String) -> Result<(),String> {
        if self.profiles.iter().any(|p|p.id!=id&&p.games.contains(&key)) {
            return Err("Этот EXE уже назначен другому профилю.".into());
        }
        let p=self.get_mut(id)?;
        if p.games.contains(&key) {return Ok(());}
        if p.games.len()>=MAX_GAMES {return Err("Достигнут лимит игр профиля.".into());}
        p.games.push(key);
        p.games.sort();
        Ok(())
    }
    pub fn unbind_game(&mut self,id:&str,path:&str) -> Result<(),String> {
        let key=normalize_game_path(path)?;
        self.get_mut(id)?.games.retain(|p|p!=&key);
        Ok(())
    }
    pub fn associate_device(&mut self,device:&str,id:Option<&str>) -> Result<(),String> {
        if !valid_device(device) {return Err("Некорректный идентификатор контроллера.".into());}
        match id {
            Some(id) => {
                if self.get(id).is_none() {return Err("Профиль не найден.".into());}
                if self.devices.len()>=MAX_DEVICES&&!self.devices.contains_key(device) {return Err("Достигнут лимит устройств.".into());}
                self.devices.insert(device.into(),id.into());
            }
            None => {self.devices.remove(device);}
        }
        Ok(())
    }
    pub fn select_manual(&mut self,id:&str,device:Option<&str>) -> Result<(),String> {
        if self.get(id).is_none() {return Err("Профиль не найден.".into());}
        if let Some(device)=device {
            self.associate_device(device,Some(id))?;
        } else {
            self.manual=id.into();
        }
        Ok(())
    }
    pub fn manual_id(&self) -> &str { &self.manual }
    pub fn device_profile(&self,device:&str) -> Option<&str> {self.devices.get(device).map(String::as_str)}
    pub fn game_paths(&self) -> Vec<String> {
        if !self.auto_switch {return Vec::new();}
        self.profiles.iter().flat_map(|p|p.games.iter().cloned()).collect::<BTreeSet<_>>().into_iter().collect()
    }
}

// Only rooted DOS or UNC executable paths. Canonicalize explicit files at bind time;
// process matching is by the full normalized path, not a basename or substring.
pub fn normalize_game_path(path:&str) -> Result<String,String> {
    let invalid=||"Требуется абсолютный путь к EXE игры.".to_owned();
    if path.len()>32767 || path.contains(['\0','"','<','>','|','?','*']) && !path.starts_with(r"\\?\") {
        return Err(invalid());
    }
    let s=path.replace('/',"\\");
    let s=if s.get(..8).is_some_and(|v|v.eq_ignore_ascii_case(r"\\?\UNC\")) {
        format!(r"\\{}", &s[8..])
    } else if let Some(s)=s.strip_prefix(r"\\?\"){s.to_owned()} else {s};
    let bad=|part:&str|part.is_empty()||part.ends_with([' ','.'])||part.chars().any(|c|c.is_control()||matches!(c,':'|'"'|'<'|'>'|'|'|'?'|'*'));
    let (root,tail)=if s.as_bytes().get(0..3).is_some_and(|b|b[0].is_ascii_alphabetic()&&b[1]==b':'&&b[2]==b'\\') {
        (s[..3].to_owned(), &s[3..])
    } else if let Some(body)=s.strip_prefix(r"\\") {
        let mut fields=body.splitn(3,'\\');
        let server=fields.next().ok_or_else(invalid)?;
        let share=fields.next().ok_or_else(invalid)?;
        if bad(server)||bad(share)||matches!(server,"."|"..")||matches!(share,"."|".."){return Err(invalid());}
        (format!(r"\\{server}\{share}\"),fields.next().ok_or_else(invalid)?)
    } else {return Err(invalid());};
    let mut parts=Vec::new();
    for part in tail.split('\\') {
        match part {
            ""|"."=>{},
            ".."=>{if parts.pop().is_none(){return Err(invalid());}},
            _ if bad(part)=>return Err(invalid()),
            _=>parts.push(part),
        }
    }
    let last=parts.last().ok_or_else(invalid)?;
    if !last.get(last.len().saturating_sub(4)..).is_some_and(|s|s.eq_ignore_ascii_case(".exe"))||last.len()<=4 {
        return Err(invalid());
    }
    Ok((root+&parts.join("\\")).to_lowercase())
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SelectionSource { Manual, Device, Game(String) }
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Selection { pub id:String, pub source:SelectionSource }
#[derive(Default)]
pub struct Selector { manual_holds:BTreeMap<Option<String>,BTreeSet<String>> }
impl Selector {
    // Each controller has its own explicit manual override until the matching game set changes.
    pub fn manual_override(&mut self,device:Option<&str>,running:&BTreeSet<String>) {
        let key=device.filter(|id|valid_device(id)).map(str::to_owned);
        if self.manual_holds.len()<MAX_DEVICES+1||self.manual_holds.contains_key(&key){
            self.manual_holds.insert(key,running.clone());
        }
    }
    pub fn choose(&mut self,store:&ProfileStore,device:Option<&str>,running:&BTreeSet<String>) -> Selection {
        let configured:BTreeSet<_>=store.game_paths().into_iter().collect();
        let matched:BTreeSet<_>=running.intersection(&configured).cloned().collect();
        self.manual_holds.retain(|_,games|store.auto_switch&&games==&matched);
        let key=device.filter(|id|valid_device(id)).map(str::to_owned);
        if store.auto_switch&&!self.manual_holds.contains_key(&key) {
            // Stable deterministic ordering when several bound games are running.
            if let Some(path)=matched.iter().next() {
                if let Some(p)=store.profiles.iter().find(|p|p.games.contains(path)) {
                    return Selection{id:p.id.clone(),source:SelectionSource::Game(path.clone())};
                }
            }
        }
        if let Some(id)=device.and_then(|d|store.device_profile(d)) {
            return Selection{id:id.into(),source:SelectionSource::Device};
        }
        Selection{id:store.manual.clone(),source:SelectionSource::Manual}
    }
}

pub fn scan_games(paths:&[String]) -> Result<BTreeSet<String>,String> {
    use windows_sys::Win32::{Foundation::*,System::{Diagnostics::ToolHelp::*,Threading::*}};
    let paths:BTreeSet<String>=paths.iter().map(|p|normalize_game_path(p)).collect::<Result<_,_>>()?;
    if paths.is_empty(){return Ok(BTreeSet::new());}
    let names:BTreeSet<_>=paths.iter().filter_map(|p|p.rsplit('\\').next()).collect();
    struct Handle(HANDLE);
    impl Drop for Handle {fn drop(&mut self){unsafe{CloseHandle(self.0);}}}
    unsafe {
        let snapshot=CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS,0);
        if snapshot==INVALID_HANDLE_VALUE {return Err(io::Error::last_os_error().to_string());}
        let snapshot=Handle(snapshot);
        let mut entry:PROCESSENTRY32W=std::mem::zeroed();
        entry.dwSize=std::mem::size_of::<PROCESSENTRY32W>() as u32;
        let mut ok=Process32FirstW(snapshot.0,&mut entry)!=0;
        let mut result=BTreeSet::new();
        let mut incomplete=false;
        while ok {
            let end=entry.szExeFile.iter().position(|v|*v==0).unwrap_or(entry.szExeFile.len());
            let basename=String::from_utf16_lossy(&entry.szExeFile[..end]).to_lowercase();
            // The snapshot gives basenames; never open unrelated applications.
            if names.contains(basename.as_str()) {
                let process=OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION,0,entry.th32ProcessID);
                if process.is_null() {
                    // A process may exit between enumeration and opening. Access-denied is
                    // ambiguous; retain the previous result rather than falsely reporting stop.
                    if GetLastError()!=ERROR_INVALID_PARAMETER {incomplete=true;}
                } else {
                    let process=Handle(process);
                    let mut text=vec![0u16;32768];
                    let mut n=text.len() as u32;
                    if QueryFullProcessImageNameW(process.0,0,text.as_mut_ptr(),&mut n)!=0 {
                        if let Ok(key)=normalize_game_path(&String::from_utf16_lossy(&text[..n as usize])) {
                            if paths.contains(&key){result.insert(key);}
                        }
                    } else {incomplete=true;}
                }
            }
            ok=Process32NextW(snapshot.0,&mut entry)!=0;
        }
        if GetLastError()!=ERROR_NO_MORE_FILES {return Err(io::Error::last_os_error().to_string());}
        if incomplete {return Err("Не удалось проверить один из выбранных процессов. Последний профиль сохранён.".into());}
        Ok(result)
    }
}

// Latest-value mailbox: no accumulating process lists while the app is in the tray.
type ScanResult=Result<BTreeSet<String>,String>;
enum WatchCommand { Paths(u64,Vec<String>), Stop }
pub struct GameWatcher {
    tx:mpsc::Sender<WatchCommand>,
    result:Arc<Mutex<Option<(u64,ScanResult)>>>,
    revision:u64,
    paths:Vec<String>,
    thread:Option<thread::JoinHandle<()>>,
}
impl GameWatcher {
    pub fn new() -> Self {Self::with_wake(||{})}
    pub fn with_wake(wake:impl Fn()+Send+'static) -> Self {
        let (tx,rx)=mpsc::channel();
        let result=Arc::new(Mutex::new(None));
        let sink=Arc::clone(&result);
        let thread=thread::spawn(move||{
            let mut revision=0;
            let mut paths=Vec::new();
            let mut previous=None;
            loop {
                let next=if paths.is_empty(){rx.recv().map_err(|_|mpsc::RecvTimeoutError::Disconnected)}
                    else {rx.recv_timeout(Duration::from_secs(1))};
                match next {
                    Ok(WatchCommand::Stop)|Err(mpsc::RecvTimeoutError::Disconnected)=>break,
                    Ok(WatchCommand::Paths(r,p))=>{revision=r;paths=p;previous=None;},
                    Err(mpsc::RecvTimeoutError::Timeout)=>{}
                }
                let current=scan_games(&paths);
                if previous.as_ref()!=Some(&current) {
                    if let Ok(mut slot)=sink.lock(){*slot=Some((revision,current.clone()));}
                    previous=Some(current);
                    wake();
                }
            }
        });
        Self{tx,result,revision:0,paths:vec![],thread:Some(thread)}
    }
    pub fn set_paths(&mut self,mut paths:Vec<String>){
        paths.sort(); paths.dedup();
        if paths==self.paths{return;}
        self.revision=self.revision.wrapping_add(1);
        self.paths=paths.clone();
        let _=self.tx.send(WatchCommand::Paths(self.revision,paths));
    }
    pub fn poll(&self)->Option<ScanResult>{
        let item=self.result.lock().ok()?.take()?;
        (item.0==self.revision).then_some(item.1)
    }
}
impl Drop for GameWatcher {fn drop(&mut self){let _=self.tx.send(WatchCommand::Stop);if let Some(t)=self.thread.take(){let _=t.join();}}}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn exact_normalized_paths_and_no_aliases(){
        assert_eq!(normalize_game_path(r"\\?\C:\Games\GAME.EXE").unwrap(),r"c:\games\game.exe");
        assert_eq!(normalize_game_path("C:/Games/Old/../GAME.EXE").unwrap(),r"c:\games\game.exe");
        assert_eq!(normalize_game_path(r"\\?\UNC\Server\Share\Game.exe").unwrap(),r"\\server\share\game.exe");
        for bad in ["game.exe","C:game.exe",r"C:\..\game.exe",r"\\.\device\game.exe",
            r"C:\Games\game.exe:stream",r"C:\Games\*.exe",r"C:\Games\g .\game.exe","a.txt"] {
            assert!(normalize_game_path(bad).is_err(),"{bad}");
        }
    }
    #[test]
    fn deterministic_auto_and_manual_override_and_device_fallback(){
        let mut s=ProfileStore::default();
        let a=s.create("A",json!({"dead":7})).unwrap();
        let b=s.create("B",json!({"dead":8})).unwrap();
        let pa=normalize_game_path(r"C:\A\game.exe").unwrap();
        let pb=normalize_game_path(r"D:\B\game.exe").unwrap();
        s.bind_normalized(&a,pa.clone()).unwrap();
        s.bind_normalized(&b,pb.clone()).unwrap();
        assert!(s.bind_normalized(&b,pa.clone()).is_err());
        let mut selector=Selector::default();
        let mut running=BTreeSet::from([pa.clone(),pb.clone()]);
        assert_eq!(selector.choose(&s,None,&running).id,DEFAULT_ID);
        s.auto_switch=true;
        assert_eq!(selector.choose(&s,None,&running).id,a);
        s.select_manual(&b,None).unwrap();
        selector.manual_override(None,&running);
        assert_eq!(selector.choose(&s,None,&running).source,SelectionSource::Manual);
        running.remove(&pb);
        assert_eq!(selector.choose(&s,None,&running).id,a);
        running.clear();
        assert_eq!(selector.choose(&s,None,&running).id,b);
        s.associate_device("ds5-001122aabbcc",Some(&a)).unwrap();
        assert_eq!(selector.choose(&s,Some("ds5-001122aabbcc"),&running).id,a);
        assert_eq!(selector.choose(&s,Some("edge-112233aabbcc"),&running).id,b);
        assert_eq!(ProfileStore::parse(&s.json()).unwrap(),s);
        s.delete(&a).unwrap();
        assert!(s.device_profile("ds5-001122aabbcc").is_none());
        assert!(s.delete(DEFAULT_ID).is_err());
        assert!(s.associate_device("endpoint:hid-path",Some(DEFAULT_ID)).is_err());
    }
    #[test]
    fn per_device_manual_choice_and_hold_do_not_leak_to_other_pads(){
        let mut store=ProfileStore::default();
        let game=store.create("Game",json!({"dead":6})).unwrap();
        let personal=store.create("Personal",json!({"dead":15})).unwrap();
        let path=normalize_game_path(r"C:\Games\game.exe").unwrap();
        store.bind_normalized(&game,path.clone()).unwrap();
        store.auto_switch=true;
        let a="ds5-001122aabbcc";
        let b="edge-112233aabbcc";
        let running=BTreeSet::from([path]);
        let mut selector=Selector::default();
        store.select_manual(&personal,Some(a)).unwrap();
        assert_eq!(store.manual_id(),DEFAULT_ID);
        selector.manual_override(Some(a),&running);
        assert_eq!(selector.choose(&store,Some(a),&running).id,personal);
        assert_eq!(selector.choose(&store,Some(b),&running).id,game);
        assert_eq!(selector.choose(&store,Some(a),&running).id,personal);
        let stopped=BTreeSet::new();
        assert_eq!(selector.choose(&store,Some(b),&stopped).id,DEFAULT_ID);
        assert_eq!(selector.choose(&store,Some(a),&stopped).id,personal);
    }
    #[test]
    fn named_profile_disk_round_trip_and_legacy_is_preserved(){
        static NEXT:AtomicU64=AtomicU64::new(0);
        let dir=std::env::temp_dir().join(format!("kurosense-profile-test-{}-{}",std::process::id(),NEXT.fetch_add(1,Ordering::Relaxed)));
        fs::create_dir(&dir).unwrap();
        struct Temp(PathBufForTest);
        type PathBufForTest=std::path::PathBuf;
        impl Drop for Temp{fn drop(&mut self){let _=fs::remove_dir_all(&self.0);}}
        let _cleanup=Temp(dir.clone());
        let legacy=dir.join("profiles.json");
        let old=json!({"dead":12,"lighting":{"rgb":null,"players":null}});
        fs::write(&legacy,old.to_string()).unwrap();
        let old_bytes=fs::read(&legacy).unwrap();
        let mut store=ProfileStore::load(&dir).unwrap();
        assert_eq!(store.get(DEFAULT_ID).unwrap().settings,old);
        let id=store.create("Новый",json!({"dead":22,"feedback":{"hdGain":80}})).unwrap();
        let first=dir.join("one");let second=dir.join("two");
        fs::create_dir(&first).unwrap();fs::create_dir(&second).unwrap();
        let exe1=first.join("same.exe");let exe2=second.join("same.exe");
        fs::write(&exe1,b"test only, never executed").unwrap();
        fs::write(&exe2,b"test only, never executed").unwrap();
        store.bind_game(DEFAULT_ID,&exe1).unwrap();
        store.bind_game(&id,&exe2).unwrap();
        assert!(store.bind_game(&id,&exe1).is_err());
        store.select_manual(&id,Some("ds5-001122aabbcc")).unwrap();
        store.save(&dir).unwrap();
        assert_eq!(ProfileStore::load(&dir).unwrap(),store);
        store.rename(&id,"Изменённый").unwrap();
        store.save(&dir).unwrap(); // exact replacement of existing file
        assert_eq!(ProfileStore::load(&dir).unwrap(),store);
        assert_eq!(fs::read(&legacy).unwrap(),old_bytes);
        let unknown=dir.join("named-profiles.json");
        fs::write(&unknown,b"{\"version\":99}").unwrap();
        assert!(ProfileStore::load(&dir).is_err());
        assert_eq!(fs::read(&unknown).unwrap(),b"{\"version\":99}");
    }
    #[test]
    fn store_version_limits_and_duplicate_names(){
        let mut s=ProfileStore::default();
        let id=s.create("Test",json!({"lighting":{"rgb":null},"feedback":{"rumbleGain":42}})).unwrap();
        assert!(s.create("test",json!({})).is_err());
        assert!(s.update(&id,json!([])).is_err());
        let mut data=s.json();
        data["version"]=json!(99);
        assert!(ProfileStore::parse(&data).is_err());
        assert_eq!(ProfileStore::parse(&s.json()).unwrap(),s);
        assert!(scan_games(&[]).unwrap().is_empty()); // no Windows processes enumerated
    }
}
