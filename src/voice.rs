//! Offline push-to-talk. Only a held & explicitly opted-in control can open Windows'
//! default microphone; samples are bounded, held only in RAM, and never sent over the
//! network. Recognized phrases map only to values in a pre-built command table.
use std::{
    collections::{BTreeMap, BTreeSet},
    sync::{
        atomic::{AtomicBool, Ordering},
        mpsc::{self, Receiver, Sender},
        Arc,
    },
    time::Duration,
};

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum VoiceAction {
    Profile(String),
    Light(bool),
    Haptics(bool),
    TriggerMode(String),
}
type Answer = Result<Option<VoiceAction>, String>;
type Grammar = BTreeMap<String, VoiceAction>;

fn norm(text: &str) -> String {
    text.split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .to_lowercase()
}

fn table(locale: &str, profiles: &[String]) -> Result<Grammar, String> {
    let lang = locale.split('-').next().unwrap_or("").to_ascii_lowercase();
    if !matches!(lang.as_str(), "en" | "ru")
        || locale.len() > 16
        || !locale.bytes().all(|c| c.is_ascii_alphabetic() || c == b'-')
    {
        return Err("Choose an installed English or Russian desktop speech recognizer.".into());
    }
    let ru = lang == "ru";
    let mut t = Grammar::new();
    for (en, rs, action) in [
        ("light on", "включить подсветку", VoiceAction::Light(true)),
        (
            "light off",
            "выключить подсветку",
            VoiceAction::Light(false),
        ),
        (
            "haptics on",
            "включить вибрацию",
            VoiceAction::Haptics(true),
        ),
        (
            "haptics off",
            "выключить вибрацию",
            VoiceAction::Haptics(false),
        ),
        (
            "triggers off",
            "триггеры выключить",
            VoiceAction::TriggerMode("off".into()),
        ),
        (
            "triggers resistance",
            "триггеры сопротивление",
            VoiceAction::TriggerMode("resistance".into()),
        ),
        (
            "triggers pulse",
            "триггеры импульс",
            VoiceAction::TriggerMode("pulse".into()),
        ),
    ] {
        t.insert(if ru { rs } else { en }.into(), action);
    }
    let mut ambiguous = BTreeSet::new();
    for name in profiles.iter().take(128) {
        if name.is_empty()
            || name.chars().count() > 48
            || !name
                .chars()
                .all(|c| c.is_alphanumeric() || matches!(c, ' ' | '-' | '_' | '\''))
        {
            continue;
        }
        let spoken = norm(&name.replace(['-', '_'], " "));
        if spoken.is_empty() {
            continue;
        }
        let key = format!("{} {}", if ru { "профиль" } else { "profile" }, spoken);
        let action = VoiceAction::Profile(name.clone());
        if let Some(prev) = t.insert(key.clone(), action.clone()) {
            if prev != action {
                ambiguous.insert(key);
            }
        }
    }
    for key in ambiguous {
        t.remove(&key);
    }
    Ok(t)
}

fn b64(bytes: &[u8]) -> String {
    const T: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut text = String::with_capacity(4 * bytes.len().div_ceil(3));
    for a in bytes.chunks(3) {
        let n = ((a[0] as u32) << 16)
            | ((a.get(1).copied().unwrap_or(0) as u32) << 8)
            | a.get(2).copied().unwrap_or(0) as u32;
        for (i, shift) in [18, 12, 6, 0].iter().enumerate() {
            text.push(if i > a.len() {
                '='
            } else {
                T[((n >> shift) & 63) as usize] as char
            });
        }
    }
    text
}

pub struct VoiceSession {
    stop: Option<Sender<()>>,
    abandoned: Arc<AtomicBool>,
    listening: Arc<AtomicBool>,
    rx: Receiver<Answer>,
    done: bool,
}
impl VoiceSession {
    pub fn begin(opt_in: bool, locale: &str, profiles: &[String]) -> Result<Self, String> {
        if !opt_in {
            return Err("Enable local push-to-talk first.".into());
        }
        let grammar = table(locale, profiles)?;
        let (tx, rx) = mpsc::channel();
        let (stop, stop_rx) = mpsc::channel();
        let listening = Arc::new(AtomicBool::new(false));
        let flag = listening.clone();
        let abandoned = Arc::new(AtomicBool::new(false));
        let cancel = abandoned.clone();
        let lang = locale.to_owned();
        std::thread::Builder::new()
            .name("ks-local-ptt".into())
            .spawn(move || {
                let result = run(lang, grammar, stop_rx, cancel, flag.clone());
                flag.store(false, Ordering::Release);
                let _ = tx.send(result);
            })
            .map_err(|e| format!("Could not start push-to-talk: {e}"))?;
        Ok(Self {
            stop: Some(stop),
            abandoned,
            listening,
            rx,
            done: false,
        })
    }
    pub fn is_listening(&self) -> bool {
        self.listening.load(Ordering::Acquire)
    }
    pub fn release(&mut self) {
        if let Some(s) = self.stop.take() {
            let _ = s.send(());
        }
    }
    /// None = not finished; Some(Ok(None)) = silence/release before ready/no confident match.
    pub fn poll(&mut self) -> Option<Answer> {
        if self.done {
            return None;
        }
        match self.rx.try_recv() {
            Ok(a) => {
                self.done = true;
                Some(a)
            }
            Err(mpsc::TryRecvError::Empty) => None,
            Err(mpsc::TryRecvError::Disconnected) => {
                self.done = true;
                Some(Err("Local speech worker stopped.".into()))
            }
        }
    }
}
impl Drop for VoiceSession {
    fn drop(&mut self) {
        self.abandoned.store(true, Ordering::Release);
        self.release();
    }
}

#[cfg(not(windows))]
fn run(_: String, _: Grammar, _: Receiver<()>, _: Arc<AtomicBool>, _: Arc<AtomicBool>) -> Answer {
    Err("Windows desktop speech recognition is unavailable on this system.".into())
}

#[cfg(windows)]
fn run(
    lang: String,
    grammar: Grammar,
    stop: Receiver<()>,
    cancel: Arc<AtomicBool>,
    listening: Arc<AtomicBool>,
) -> Answer {
    use std::{
        io::{BufRead, BufReader, Write},
        os::windows::process::CommandExt,
        process::{Child, Command, Stdio},
        time::Instant,
    };
    struct Reap(Child);
    impl Drop for Reap {
        fn drop(&mut self) {
            let _ = self.0.kill();
            let _ = self.0.wait();
        }
    }
    // Absolute system executable, static helper code. Neither recognizer text nor profile
    // names are substituted into a shell command. Only base64 JSON and PCM use stdin.
    let path = std::path::PathBuf::from(
        std::env::var_os("SystemRoot").ok_or("Windows system folder not found.")?,
    )
    .join("System32")
    .join("WindowsPowerShell")
    .join("v1.0")
    .join("powershell.exe");
    let mut child = Reap(
        Command::new(path)
            .args([
                "-NoLogo",
                "-NoProfile",
                "-NonInteractive",
                "-Command",
                ENGINE,
            ])
            .creation_flags(0x08000000)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
            .map_err(|e| format!("Cannot start Windows desktop speech: {e}"))?,
    );
    let mut pipe = child.0.stdin.take().ok_or("Missing speech input pipe.")?;
    let output = child.0.stdout.take().ok_or("Missing speech status pipe.")?;
    let (o, lines) = mpsc::channel::<String>();
    std::thread::Builder::new()
        .name("ks-speech-status".into())
        .spawn(move || {
            for l in BufReader::new(output).lines().map_while(Result::ok) {
                if l.len() > 128 || o.send(l).is_err() {
                    break;
                }
            }
        })
        .map_err(|e| e.to_string())?;
    let words = grammar.keys().cloned().collect::<Vec<_>>();
    let parameters = serde_json::json!({"locale":lang,"words":words});
    writeln!(pipe, "{}", b64(parameters.to_string().as_bytes()))
        .map_err(|_| "Speech component did not accept the command list.")?;
    let wait = |deadline: Duration, starting: bool| -> Result<Option<String>, String> {
        let limit = Instant::now() + deadline;
        loop {
            if cancel.load(Ordering::Acquire)
                || (starting && !matches!(stop.try_recv(), Err(mpsc::TryRecvError::Empty)))
            {
                return Ok(None);
            }
            match lines.recv_timeout(Duration::from_millis(20)) {
                Ok(l) => return Ok(Some(l)),
                Err(mpsc::RecvTimeoutError::Disconnected) => {
                    return Err(
                        "Windows desktop speech unavailable or blocked by system policy.".into(),
                    )
                }
                _ => {}
            }
            if Instant::now() >= limit {
                return Err("Local speech engine did not respond in time.".into());
            }
        }
    };
    let Some(first) = wait(Duration::from_secs(12), true)? else {
        return Ok(None);
    };
    match first.trim() {
        "READY" => {}
        "NO_ENGINE" => {
            return Err(format!(
                "No installed local Windows desktop speech recognizer for {lang}."
            ))
        }
        _ => {
            return Err("Could not initialize Windows desktop speech or its local grammar.".into())
        }
    }
    if cancel.load(Ordering::Acquire) || !matches!(stop.try_recv(), Err(mpsc::TryRecvError::Empty))
    {
        return Ok(None);
    }
    let pcm = record_mono(&stop, &cancel, &listening)?;
    if cancel.load(Ordering::Acquire) || pcm.len() < 3200 {
        return Ok(None);
    }
    writeln!(pipe, "{}", b64(&pcm)).map_err(|_| "Local speech worker closed unexpectedly.")?;
    drop(pipe);
    drop(pcm);
    let Some(last) = wait(Duration::from_secs(8), false)? else {
        return Ok(None);
    };
    match last.trim() {
        "NONE" => Ok(None),
        s if s.starts_with("MATCH:") => {
            let i = s[6..]
                .parse::<usize>()
                .map_err(|_| "Invalid reply from local recognizer.")?;
            let word = words.get(i).ok_or("Unrecognized grammar entry.")?;
            Ok(grammar.get(word).cloned())
        }
        _ => Err("Local Windows speech recognition failed.".into()),
    }
}

// The backend never attaches a microphone to SAPI, which otherwise may continue
// receiving input after RecognizeAsyncStop. Only the already-released buffer reaches SAPI.
#[cfg(windows)]
const ENGINE: &str = r#"
$ErrorActionPreference='Stop'
$r=$null
try {
 Add-Type -AssemblyName System.Speech
 $cfg=[Text.Encoding]::UTF8.GetString([Convert]::FromBase64String([Console]::ReadLine())) | ConvertFrom-Json
 $lang=([string]$cfg.locale).Split('-')[0]
 $installed=@([System.Speech.Recognition.SpeechRecognitionEngine]::InstalledRecognizers() | Where-Object {
   $_.Culture.TwoLetterISOLanguageName -eq $lang -and ($_.AdditionalInfo['Vendor'] -like 'Microsoft*' -or $_.Name -like 'Microsoft Speech Recognizer*')
 })
 $id=$installed | Where-Object {$_.Culture.Name -eq $cfg.locale} | Select-Object -First 1
 if (-not $id) { $id=$installed | Select-Object -First 1 }
 if (-not $id) { [Console]::WriteLine('NO_ENGINE'); exit }
 $r=[System.Speech.Recognition.SpeechRecognitionEngine]::new($id)
 $words=[string[]]$cfg.words
 $choice=[System.Speech.Recognition.Choices]::new()
 $choice.Add($words)
 $builder=[System.Speech.Recognition.GrammarBuilder]::new()
 $builder.Culture=$id.Culture
 $builder.Append($choice)
 $r.LoadGrammar([System.Speech.Recognition.Grammar]::new($builder))
 [Console]::WriteLine('READY'); [Console]::Out.Flush()
 $line=[Console]::ReadLine()
 if (!$line -or $line.Length -gt 350000) { [Console]::WriteLine('NONE'); exit }
 $bytes=[Convert]::FromBase64String($line)
 $stream=[IO.MemoryStream]::new($bytes,$false)
 $fmt=[System.Speech.AudioFormat.SpeechAudioFormatInfo]::new(16000,[System.Speech.AudioFormat.AudioBitsPerSample]::Sixteen,[System.Speech.AudioFormat.AudioChannel]::Mono)
 $r.SetInputToAudioStream($stream,$fmt)
 $result=$r.Recognize([TimeSpan]::FromSeconds(6))
 if ($result -and $result.Confidence -ge 0.75) {
    $i=[Array]::IndexOf($words,$result.Text.ToLowerInvariant())
    if ($i -ge 0) { [Console]::WriteLine('MATCH:'+$i); exit }
 }
 [Console]::WriteLine('NONE')
} catch { [Console]::WriteLine('ENGINE_ERROR') } finally { if($r) { $r.Dispose() } }
"#;

#[cfg(windows)]
fn record_mono(
    stop: &Receiver<()>,
    cancel: &AtomicBool,
    listening: &AtomicBool,
) -> Result<Vec<u8>, String> {
    use std::{
        mem::size_of,
        ptr::{addr_of, null_mut},
    };
    use windows_sys::Win32::Media::Audio::*;
    static BUSY: AtomicBool = AtomicBool::new(false);
    if BUSY
        .compare_exchange(false, true, Ordering::AcqRel, Ordering::Acquire)
        .is_err()
    {
        return Err("A microphone session is already active.".into());
    }
    struct Unlock;
    impl Drop for Unlock {
        fn drop(&mut self) {
            BUSY.store(false, Ordering::Release);
        }
    }
    let guard = Unlock;
    let fmt = WAVEFORMATEX {
        wFormatTag: 1,
        nChannels: 1,
        nSamplesPerSec: 16000,
        nAvgBytesPerSec: 32000,
        nBlockAlign: 2,
        wBitsPerSample: 16,
        cbSize: 0,
    };
    let mut h = null_mut();
    let size = size_of::<WAVEHDR>() as u32;
    let mut data = vec![0u8; 32000 * 8];
    let mut header = Box::new(WAVEHDR::default());
    header.lpData = data.as_mut_ptr();
    header.dwBufferLength = data.len() as u32;
    // Both heap allocations stay pinned until waveInReset returns the one queued buffer.
    unsafe {
        let code = waveInOpen(&mut h, WAVE_MAPPER, &fmt, 0, 0, CALLBACK_NULL);
        if code != 0 {
            return Err(format!(
                "Default microphone unavailable (Windows {code}); check Windows microphone access."
            ));
        }
        let code = waveInPrepareHeader(h, &mut *header, size);
        if code != 0 {
            waveInClose(h);
            return Err(format!("Microphone buffer preparation failed ({code})."));
        }
        let code = waveInAddBuffer(h, &mut *header, size);
        let active = !cancel.load(Ordering::Acquire)
            && matches!(stop.try_recv(), Err(mpsc::TryRecvError::Empty));
        let code = if code == 0 && active {
            waveInStart(h)
        } else {
            code
        };
        if code == 0 && active {
            listening.store(true, Ordering::Release);
            let _ = stop.recv_timeout(Duration::from_secs(8));
        }
        listening.store(false, Ordering::Release);
        waveInReset(h);
        if waveInUnprepareHeader(h, &mut *header, size) != 0 {
            // Faulting driver still owns the pinned addresses. Never free them underneath
            // it and do not open another capture session until restart.
            std::mem::forget(data);
            std::mem::forget(header);
            std::mem::forget(guard);
            return Err(
                "Microphone driver did not release its buffer. Restart KuroSense before retrying."
                    .into(),
            );
        }
        let count = addr_of!(header.dwBytesRecorded).read_unaligned() as usize;
        waveInClose(h);
        if code != 0 {
            return Err(format!(
                "Could not start microphone input (Windows {code})."
            ));
        }
        data.truncate(count.min(data.len()) & !1);
        Ok(data)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn base64_wire() {
        assert_eq!(b64(b""), "");
        assert_eq!(b64(b"f"), "Zg==");
        assert_eq!(b64(b"fo"), "Zm8=");
        assert_eq!(b64(b"foo"), "Zm9v");
    }
    #[test]
    fn presets_and_named_profiles() {
        let t = table("ru-RU", &["Гонки".into()]).unwrap();
        assert_eq!(
            t.get("профиль гонки"),
            Some(&VoiceAction::Profile("Гонки".into()))
        );
        assert_eq!(
            t.get("включить вибрацию"),
            Some(&VoiceAction::Haptics(true))
        );
        assert!(!t.contains_key("включить микрофон"));
    }
    #[test]
    fn no_unlisted_or_ambiguous_names() {
        let t = table(
            "en-US",
            &[
                "Night Run".into(),
                "night_run".into(),
                "x; start cmd".into(),
            ],
        )
        .unwrap();
        assert!(!t.contains_key("profile night run"));
        assert!(!t.keys().any(|k| k.contains("cmd")));
        assert_eq!(
            t.get("triggers pulse"),
            Some(&VoiceAction::TriggerMode("pulse".into()))
        );
        assert!(!t.contains_key("delete profile work"));
    }
    #[test]
    fn rejected_before_mic_access() {
        assert!(VoiceSession::begin(false, "en-US", &[]).is_err());
        assert!(VoiceSession::begin(true, "xx", &[]).is_err());
    }
}
