#![windows_subsystem = "windows"]
mod audio;
mod hd_test;
mod fleet;
mod feedback;
mod telemetry;
mod profiles;
mod lifecycle;
mod voice;
use fleet::worker;
mod bridge;
mod io;
mod i18n;
mod instance;
mod lighting;
mod mod_catalog;
mod motion;
mod pad;
mod protocol;
mod sensor_filter;
mod ui;
mod xbox;
use protocol::{Effect, Output};
use serde_json::{json, Value};
use std::{
    fs,
    path::PathBuf,
    sync::mpsc,
    thread,
    time::{Duration, Instant},
};
fn dir() -> PathBuf {
    if std::env::args().any(|a| a.starts_with("--smoke")) {
        return std::env::current_dir().unwrap().join("KuroSense-test");
    }

    let p = PathBuf::from(std::env::var_os("LOCALAPPDATA").unwrap_or_default()).join("KuroSense");
    let _ = fs::create_dir_all(&p);
    p
}
fn diag() -> String {
    let mut s = format!(
        "KuroSense {}\nViGEmBus: {}\nvDS: {}\nHID targets: {}\n",
        env!("CARGO_PKG_VERSION"),
        xbox::installed(),
        bridge::ctl().exists(),
        io::pads().len()
    );
    match io::Pad::open() {
        Ok(d) => {
            s += &format!(
                "BT={} writable={} output={} edge={}\n",
                d.bt, d.writable, d.out, d.edge
            );
            let mut b = [0; 1024];
            let mut valid = 0;
            for _ in 0..32 {
                if let Ok(n) = d.h.transfer(&d.ev, &mut b, false, 0, 150) {
                    if protocol::decode(&b[..n], d.bt).is_some() {
                        valid += 1
                    }
                } else {
                    break;
                }
            }
            s += &format!("valid reports: {valid}/32, report ID: {}", b[0])
        }
        Err(e) => s += &e,
    }
    s
}
#[derive(Clone)]
struct Proxy(mpsc::Sender<Value>);
impl Proxy {
    fn send_event(&self, v: Value) -> Result<(), mpsc::SendError<Value>> {
        self.0.send(v)
    }
}
fn tell(proxy: &Proxy, s: impl ToString) {
    let _ = proxy.send_event(json!({"note":s.to_string()}));
}
fn fx(v: &Value) -> Effect {
    let n = |i: usize| v[i].as_u64().unwrap_or(0).min(255) as u8;
    Effect {
        kind: n(0),
        start: n(1),
        force: n(2),
        hz: n(3),
    }
}
fn play(d: &io::Pad, seq: &mut u8, out: Output) -> Result<(), String> {
    let mut b = out.packet(d.bt, *seq);
    *seq = (*seq + 1) & 15;
    d.send(&mut b)
}
/// Immediate, separate acknowledgement of a mode switch; never replace the
/// telemetry/input frame with this partial event. A null request is unsolicited loss.
fn emulation_result(request:Option<u64>,actual:Option<xbox::Kind>,error:Option<String>)->Value{
    let mut v=json!({"emulation_result":true,"emulation_request":request,
        "emulation":actual.map(xbox::Kind::name).unwrap_or("none"),"xb":actual==Some(xbox::Kind::Xbox)});
    if let Some(e)=error {v["emulation_error"]=json!(e);v["note"]=v["emulation_error"].clone();}
    v
}
#[test] fn failed_virtual_request_reports_actual_mode_and_correlation() {
    let v=emulation_result(Some(7),None,Some("driver error".into()));
    assert_eq!(v["emulation_request"],7);assert_eq!(v["emulation"],"none");assert_eq!(v["xb"],false);
    assert_eq!(v["emulation_error"],"driver error");assert!(v.get("online").is_none());
    let v=emulation_result(Some(8),Some(xbox::Kind::Ds4),None);
    assert_eq!(v["emulation"],"ds4");assert_eq!(v["emulation_result"],true);
    assert!(v.get("emulation_error").is_none());assert_eq!(v["xb"],false);
}
fn device_worker(rx: mpsc::Receiver<Value>, p: Proxy, mut ep: io::Endpoint) {
    let mut device: Option<io::Pad> = None;
    let mut xbox: Option<xbox::Xbox> = None;
    let mut dead = 10u8;
    let mut now = Instant::now();
    let mut scan = now;
    let mut seen = now;
    let mut pose = motion::Pose::default();
    let mut sensors = sensor_filter::Readout::default();
    let mut stick_digits = sensor_filter::StickReadout::default();
    let mut last = now;
    let mut seq = 0;
    let mut stop: Option<Instant> = None;
    let mut changed = false;
    let mut manual = false;
    let mut lighting = lighting::Lighting::default();
    let mut wanted:Option<xbox::Kind> = None;
    let mut mode_request=None::<u64>;
    let mut hd=hd_test::Test::default();
    let mut present=true;
    let mut disconnected:Option<Instant>=None;
    let mut feedback=feedback::Feedback::default();
    let mut contacts=[None;2];
    let clock=Instant::now();
    let mut meter=telemetry::ReportMeter::default();
    let mut measurement=Value::Null;
    let mut next_measurement=Instant::now();
    let mut audio_rumble:Option<([u8;2],Instant)>=None; let mut audio_dirty=false; let mut game_rumble=[0u8;2]; let mut idle=lifecycle::IdleTracker::default(); let mut idle_minutes:Option<u32>=None; let mut sig=telemetry::ClassicSignalProbe::default();
    loop {
        if disconnected.is_some_and(|t| t.elapsed()>=Duration::from_secs(5)) && (xbox.is_some() || wanted.is_some()){
            xbox=None;wanted=None;
            let _=p.send_event(emulation_result(mode_request.take(),None,Some("Virtual target released after reconnect timeout".into())));
            let _=p.send_event(json!({"online":false,"xb":false,"emulation":"none","error":"Virtual target released after reconnect timeout"}));
        }
        if device.is_none() && Instant::now() >= scan && present {
            scan = Instant::now() + Duration::from_millis(1300);
            match io::Pad::verified(&ep) {
                Ok(d) => {
                    seen = Instant::now();
                    pose = motion::Pose::default();
                    sensors = sensor_filter::Readout::default();
                    stick_digits = sensor_filter::StickReadout::default();
                    device = Some(d);
                    lighting.connection_changed();
                    feedback.connection_changed();contacts=[None;2];idle.reset();audio_rumble=None;audio_dirty=false;game_rumble=[0;2];
                    meter=Default::default();measurement=Value::Null;next_measurement=Instant::now();
                    seq = 0;
                    changed = false;
                    manual = false;
                    stop = None;
                }
                Err(e) => {
                    let _=p.send_event(json!({"online":false,"error":e,"vigem":xbox::installed(),"vds":bridge::ctl().is_file(),"xb":false}));
                }
            }
        }
        if let Some(kind)=wanted.filter(|_|device.is_some() && xbox.is_none() && !ep.virtual_usb && disconnected.is_none()){
            match xbox::Xbox::connect_kind(kind) {
                Ok(x)=>{
                    xbox=Some(x);
                    let _=p.send_event(emulation_result(mode_request.take(),Some(kind),None));
                    tell(&p,format!("{} connected",kind.name()));
                }
                Err(e)=>{
                    wanted=None; let m=format!("{}: {e}",kind.name());
                    let _=p.send_event(emulation_result(mode_request.take(),None,Some(m)));
                }
            }
        }
        let cmd = if device.is_none() {
            rx.recv_timeout(Duration::from_millis(100)).ok()
        } else {
            rx.try_recv().ok()
        };
        if let Some(v) = cmd {
            let op = v["op"].as_str().unwrap_or("");
            match op {
                "center" => {
                    pose = motion::Pose::default();
                    sensors.center();
                }
                "exit"|"__absent"|"__endpoint" => {
                    if let Some(d)=device.take(){
                        hd.cancel(&mut seq,|b|d.send(b));
                        feedback.cancel_touch(d.writable && !ep.virtual_usb,|out|play(&d,&mut seq,out));
                        if changed || stop.is_some() || xbox.is_some() || audio_rumble.is_some() {
                            let _=play(&d,&mut seq,Output{fx:changed.then_some([Effect::default();2]),
                                rumble:Some([0;2]),..Default::default()});
                        }
                    }
                    hd.disconnected();
                    let keep=ep.stable && op!="exit";
                    if let Some(x)=xbox.as_mut(){if x.neutral().is_err() || !keep {xbox=None;wanted=None;}}
                    if op=="exit"{return;}
                    if mode_request.is_some(){
                        // Cannot acknowledge a requested target after a pipe/transport
                        // change until it has actually been created and validated.
                        if xbox.is_none(){wanted=None;let _=p.send_event(emulation_result(mode_request.take(),None,Some("Controller changed during mode switch".into())));}
                    }
                    disconnected.get_or_insert_with(Instant::now);
                    present=op=="__endpoint";
                    if present { if let Some(path)=v["path"].as_str(){ep.path=path.into();ep.bt=v["bt"]==true;} }
                    changed=false;manual=false;stop=None;scan=Instant::now();contacts=[None;2];audio_rumble=None;audio_dirty=false;game_rumble=[0;2];
                    let _=p.send_event(json!({"online":false,"xb":xbox.as_ref().is_some_and(|x|x.kind==xbox::Kind::Xbox),"emulation":xbox.as_ref().map(|x|x.kind.name()).unwrap_or("none"),"error":"Waiting for controller"}));
                }
                "xbox" | "emulation" | "__vds-lock" => {
                    let request=v["emulation_request"].as_u64();
                    let mode=if op=="__vds-lock"{None}
                        else if op=="xbox"{(v["on"]==true).then_some(xbox::Kind::Xbox)}
                        else {match v["mode"].as_str(){Some("none")=>None,Some("xbox")=>Some(xbox::Kind::Xbox),Some("ds4")=>Some(xbox::Kind::Ds4),_=>{
                            let _=p.send_event(emulation_result(request,xbox.as_ref().map(|x|x.kind),Some("Unknown emulation mode".into())));continue;
                        }}};
                    if op=="__vds-lock" && hd.active(){hd.disconnected();}
                    if let Some(n)=v["dead"].as_u64(){dead=n.min(60) as u8;}
                    if mode==wanted && xbox.as_ref().map(|x|x.kind)==mode{
                        if op!="__vds-lock"{let _=p.send_event(emulation_result(request,mode,None));}
                        continue;
                    }
                    if mode.is_some() {
                        // Also gate non-UI/voice callers. Never detach or hide anything implicitly.
                        let allowed=!ep.virtual_usb && device.is_some() && disconnected.is_none() && bridge::run("list","").ok().is_some_and(|h|io::vigem_allowed(&ep,&h));
                        if !allowed {let m="Virtual target unavailable: check ViGEmBus and detach active vDS routing first.";
                            let _=p.send_event(emulation_result(request,xbox.as_ref().map(|x|x.kind),Some(m.into()))); continue;}
                    }
                    if let Some(d)=&device {
                        hd.cancel(&mut seq,|b|d.send(b));feedback.cancel_touch(d.writable && !ep.virtual_usb,|out|play(d,&mut seq,out));
                        if xbox.is_some() || stop.is_some() {let _=play(d,&mut seq,Output{rumble:Some([0;2]),..Default::default()});}
                    }
                    if let Some(old)=mode_request.take(){
                        let _=p.send_event(emulation_result(Some(old),None,Some("Mode switch superseded".into())));
                    }
                    hd.disconnected();stop=None;xbox=None;wanted=mode;game_rumble=[0;2];audio_dirty=audio_rumble.is_some();
                    if mode.is_some(){mode_request=request;}
                    else{let _=p.send_event(emulation_result(request,None,None));}
                }
                "feedback-restore"=>{
                    if let Some(pref)=feedback::Preferences::parse(&v["feedback"]){feedback.set(pref);}
                    else{tell(&p,"Invalid feedback settings");}
                }
                "__audio-rumble"=>{if !ep.virtual_usb && !hd.active() { let input=serde_json::from_value::<[u8;2]>(v["motors"].clone()).ok(); audio_dirty|=audio_rumble.map(|x|x.0)!=input; audio_rumble=input.map(|m|(m,Instant::now())); if audio_rumble.is_some() {if let Some(d)=&device{feedback.cancel_touch(d.writable,|o|play(d,&mut seq,o));}} }}
                "idle-config"=>{idle_minutes=v["minutes"].as_u64().filter(|n|(1..=120).contains(n)).map(|n|n as u32);idle.reset();}
                "dead" => dead = v["dead"].as_u64().unwrap_or(10).min(60) as u8,
                "hd" => {
                    if let Some(d)=&device {
                        if !d.bt || !d.writable || d.out<142 || xbox.is_some() || wanted.is_some() || ep.virtual_usb || audio_rumble.is_some() {
                            tell(&p,"HD probe needs direct writable Bluetooth with no emulation or audio-rumble stream.");
                            continue;
                        }
                        if hd.active(){tell(&p,"HD test already running");continue;}
                        if feedback.hd_gain()==0{tell(&p,"HD gain is zero; increase it and apply feedback settings first");continue}
                        feedback.cancel_touch(d.writable,|o|play(d,&mut seq,o));
                        if stop.take().is_some(){
                            if let Err(e)=play(d,&mut seq,Output{rumble:Some([0;2]),..Default::default()}){tell(&p,e);continue;}
                        }
                        let init=feedback::scale_rumble(feedback.rumble([16,11]),feedback.hd_gain());
                        match hd.begin_hardware(Instant::now(),feedback.hd_gain(),init){
                            Ok(())=>tell(&p,"HD probe: brief initialization, then left and right HD signals."),
                            Err(e)=>tell(&p,e)
                        }
                    }else{tell(&p,"No active controller for HD probe");}
                }
                "lighting-restore" => {
                    if let Some(prefs) = lighting::Preferences::parse(&v["lighting"]) {
                        lighting.set(prefs);
                    } else {
                        tell(&p, "Неверные параметры подсветки");
                    }
                }
                "lights-game" => {
                    lighting.set(lighting::Preferences::default());
                }
                "color" => {
                    // Legacy command changes the RGB channel only.
                    if let Some(n) = v["hex"].as_str().filter(|s| s.len() == 6)
                        .and_then(|s| u32::from_str_radix(s, 16).ok()) {
                        let mut prefs = lighting.desired();
                        prefs.rgb = Some([(n >> 16) as u8, (n >> 8) as u8, n as u8]);
                        lighting.set(prefs);
                    }
                }
                "player-leds" => {
                    if let Some(mask) = v["mask"].as_u64().filter(|&n| n <= 31) {
                        let mut prefs = lighting.desired();
                        prefs.players = Some(mask as u8);
                        lighting.set(prefs);
                    }
                }
                "fx" | "reset" | "buzz" => {
                    if let Some(d) = &device {
                        hd.cancel(&mut seq,|b|d.send(b));feedback.cancel_touch(d.writable && !ep.virtual_usb, |o|play(d,&mut seq,o));
                        let mut out = Output::default();
                        match op {
                            "fx" => {
                                out.fx = Some([fx(&v["left"]), fx(&v["right"])]);
                                changed = true;
                                manual = true
                            }
                            "reset" => {
                                out.fx = Some([Effect::default(); 2]);
                                out.rumble = Some([0; 2]);
                                stop = None;
                                manual = false
                            }
                            "buzz" => {
                                out.rumble = Some(feedback.rumble([115, 80]));
                                stop = Some(Instant::now() + Duration::from_millis(350))
                            }
                            _ => continue,
                        }
                        match play(d, &mut seq, out) {
                            Ok(()) => {
                                if op == "reset" {
                                    changed = false
                                }
                                tell(&p, "Команда отправлена")
                            }
                            Err(e) => tell(&p, e),
                        }
                    } else {
                        tell(&p, "Нет активного геймпада")
                    }
                }
                _ => {}
            }
        }
        let Some(d) = device.as_ref() else { continue };
        if stop.is_some_and(|t| Instant::now() >= t) {
            stop = None; audio_dirty=audio_rumble.is_some()||game_rumble!=[0;2];
            let _ = play(
                d,
                &mut seq,
                Output {
                    rumble: Some([0; 2]),
                    ..Default::default()
                },
            );
        }
        if let Some(result)=hd.tick(Instant::now(),&mut seq,|b|d.send(b)){
            audio_dirty=audio_rumble.is_some();
            match result {
                Ok(())=>tell(&p,"HD reports submitted. Feel left then right; vibration itself is not verified."),
                Err(e)=>tell(&p,e)
            }
        }
        // KS_DEVICE_TICK: per-device auxiliary output/app services.
        if audio_rumble.is_some_and(|(_,t)|t.elapsed()>Duration::from_millis(180)){audio_rumble=None;audio_dirty=true;}
        if audio_dirty && d.writable && !ep.virtual_usb && !hd.active() && stop.is_none() {
            let a=audio_rumble.map(|x|x.0).unwrap_or([0;2]); let mixed=[a[0].max(game_rumble[0]),a[1].max(game_rumble[1])];
            if let Err(e)=play(d,&mut seq,Output{rumble:Some(feedback.rumble(mixed)),..Default::default()}){tell(&p,e);} audio_dirty=false;
        }
        let touch_ready=d.writable&&!ep.virtual_usb && xbox.is_none() && wanted.is_none() && !hd.active() && stop.is_none() && audio_rumble.is_none();
        feedback.touch_tick(touch_ready,clock.elapsed(),contacts,|out|play(d,&mut seq,out));
        let mut buf = [0u8; 1024];
        let r = d.h.transfer(&d.ev, &mut buf, false, 0, hd.input_timeout_ms(Instant::now()));
        now = Instant::now();
        let frame = match r {
            Ok(n) => protocol::decode(&buf[..n], d.bt),
            Err(e) if e.kind() == std::io::ErrorKind::TimedOut => None,
            Err(_) => {
                hd.disconnected();device=None;stop=None;contacts=[None;2];
                if let Some(x)=xbox.as_mut(){if x.neutral().is_err() || !ep.stable{xbox=None;wanted=None;}}
                if let Some(req)=mode_request.take(){
                    wanted=None;let _=p.send_event(emulation_result(Some(req),None,Some("Controller disconnected during mode switch".into())));
                }
                disconnected.get_or_insert(now);scan=now+Duration::from_millis(250);
                let _=p.send_event(json!({"online":false,"xb":xbox.as_ref().is_some_and(|x|x.kind==xbox::Kind::Xbox),"emulation":xbox.as_ref().map(|x|x.kind.name()).unwrap_or("none"),"error":"Controller disconnected"}));
                continue;
            }
        };
        if let Some(s) = frame {
            disconnected=None;meter.record(now);contacts=s.touches;
            idle.observe(&s,now);
            let idle_supported=ep.bt&&ep.stable&&!ep.virtual_usb&&xbox.is_none()&&wanted.is_none()&&!hd.active()&&stop.is_none()&&audio_rumble.is_none();
            if idle.take_timeout(now,idle_minutes,idle_supported) { match io::disconnect_idle_bluetooth(&ep,d) { Ok(())=>{ device=None;scan=Instant::now()+Duration::from_secs(2);idle.reset(); let _=p.send_event(json!({"online":false,"error":"Bluetooth disconnected after idle","xb":false,"emulation":"none"})); continue; }, Err(e)=>tell(&p,format!("Idle disconnect: {e}")) } }
            // Do not update while HID is read-only or a timed haptics test is in
            // progress. Game mode (both overrides absent) generates no packets.
            lighting.apply_frame(d.writable && !hd.active(),s.battery,clock.elapsed(), |out| play(d, &mut seq, out));
            feedback.apply_pending(d.writable && !hd.active(),!d.bt,|out|play(d,&mut seq,out));
            let dt = now.duration_since(seen).as_secs_f32();
            let stick_readout = stick_digits.sample(s.axes, dt);
            // Basic Bluetooth report 0x01 has controls only, no inertial samples.
            if d.bt && buf[0] == 1 {
                sensors = sensor_filter::Readout::default();
            } else {
                let rate = sensors.sample(s.gyro, s.accel, dt);
                pose.step(rate, dt);
            }
            seen = now;
            if let Some(x) = xbox.as_mut() {
                match x.state(&s,dead) {
                    Ok(Some(m)) => {
                        game_rumble=m; if stop.is_none() { let a=audio_rumble.map(|x|x.0).unwrap_or([0;2]); let mixed=[a[0].max(m[0]),a[1].max(m[1])];
                        let _ = play(
                            d,
                            &mut seq,
                            Output {
                                rumble: Some(feedback.rumble(mixed)),
                                ..Default::default()
                            },
                        ); }
                    }
                    Err(e) => {
                        let m=format!("{} input: {e}",x.kind.name());
                        xbox=None;wanted=None;game_rumble=[0;2];
                        if stop.is_none(){let a=audio_rumble.map(|x|x.0).unwrap_or([0;2]);
                            let _=play(d,&mut seq,Output{rumble:Some(feedback.rumble(a)),..Default::default()});}
                        let _=p.send_event(emulation_result(mode_request.take(),None,Some(m)));
                    }
                    _ => {}
                }
            }
            if now.duration_since(last) >= Duration::from_millis(16) {
                if now>=next_measurement {
                    let m=meter.snapshot(now);measurement=json!({"hz":m.hz,"mean_ms":m.mean_ms,"jitter_ms":m.jitter_ms,"p95_ms":m.p95_ms,"samples":m.samples,"age_ms":m.age_ms,"gaps":m.gaps,"bt_signal":sig.poll(if ep.bt&&ep.stable&&!ep.virtual_usb{ep.id.split_once('-').map(|(_,s)|s)}else{None}),"idle_seconds":idle.idle_for(now).map(|d|d.as_secs()),"idle_supported":idle_supported});
                    next_measurement=now+Duration::from_millis(240);
                }
                let readout = sensors
                    .latest()
                    .map(|v| json!({"gyro":v.gyro, "accel":v.accel}));
                let _=p.send_event(json!({"online":true,"bt":d.bt,"edge":d.edge,"writable":d.writable,"state":s.ui(),"pose":pose.0,"motion_readout":readout,"stick_readout":stick_readout,"telemetry":measurement,"xb":xbox.as_ref().is_some_and(|x|x.kind==xbox::Kind::Xbox),"emulation":xbox.as_ref().map(|x|x.kind.name()).unwrap_or("none"),"feedback":feedback.desired().ui(),"feedback_sent":feedback.sent().ui(),"feedback_pending":feedback.pending(),"hd_test":hd.state(),"feedback_error":feedback.error(),"manual":manual,"lighting":lighting.desired().ui(),"lighting_sent":lighting.sent().ui(),"lighting_pending":lighting.pending(),"lighting_error":lighting.error()}));
                last = now
            }
        } else if now.duration_since(seen) > Duration::from_secs(2) {
            if let Some(x)=xbox.as_mut(){if x.neutral().is_err() || !ep.stable {xbox=None;wanted=None;}}
            disconnected.get_or_insert(now);hd.disconnected();device=None;stop=None;contacts=[None;2];scan=now+Duration::from_millis(250);
            let _=p.send_event(json!({"online":false,"xb":false,"error":"Нет данных HID. Проверь подключение или HidHide."}));
        }
    }
}

fn probe(usb: bool) -> Result<String, String> {
    let d = io::Pad::preferred(usb)?;
    if !usb && !d.bt {
        return Err("No Bluetooth".into());
    }
    let mut seq = 0;
    let fx = Effect {
        kind: 1,
        start: 3,
        force: 4,
        hz: 0,
    };
    let mut b = [0; 1024];
    let mut log = String::new();
    for (i, duration) in [80, 340, 7000, 180].into_iter().enumerate() {
        if i > 0 {
            let out = Output {
                fx: Some(if i == 3 {
                    [Effect::default(); 2]
                } else {
                    [fx; 2]
                }),
                rumble: Some(if i == 1 { [105, 65] } else { [0, 0] }),
                ..Default::default()
            };
            let r = play(&d, &mut seq, out);
            log += &format!("output {i} {r:?}\n");
        }
        let until = Instant::now() + Duration::from_millis(duration);
        let mut valid = 0;
        let mut peak = [0u8; 2];
        let mut flags = [0u8; 2];
        while Instant::now() < until {
            if let Ok(n) = d.h.transfer(&d.ev, &mut b, false, 0, 30) {
                if let Some(frame) = protocol::decode(&b[..n], d.bt) {
                    valid += 1;
                    for j in 0..2 {
                        peak[j] = peak[j].max(frame.triggers[j]);
                        flags[j] |= b[if d.bt { 43 + j } else { 42 + j }];
                    }
                }
            }
        }
        log += &format!("valid={valid} peak={peak:?} feedback={flags:?}\n");
    }
    Ok(log)
}
fn test_hd() -> Result<String,String>{
    let d=io::Pad::open()?;
    if !d.bt || !d.writable || d.out<142{return Err("Direct writable Bluetooth only".into())}
    // Explicit CLI probe shares exactly the interactive scheduler. It does not
    // claim physical actuator response from HID write success.
    let mut seq=0;
    let mut test=hd_test::Test::default();let start=Instant::now();
    test.begin_hardware(start,100,[16,11])?;
    loop {
        if let Some(result)=test.tick(Instant::now(),&mut seq,|b|d.send(b)){
            result?;return Ok(format!("{}/{} report writes in {:?}; physical vibration unverified",hd_test::TOTAL,hd_test::TOTAL,start.elapsed()))
        }
        let mut raw=[0;1024];let _=d.h.transfer(&d.ev,&mut raw,false,0,test.input_timeout_ms(Instant::now()));
    }
}
fn main() {
    let args: Vec<_> = std::env::args().collect();
    if args.iter().any(|x| x == "--test-usb") {
        let result = probe(true)
            .map(|mut s| {
                for speaker in [false, true] {
                    s += &format!("speaker={speaker} result={:?}\n", audio::test(speaker));
                }
                s
            })
            .unwrap_or_else(|e| e);
        let _ = fs::write("KuroSense-usb.txt", result);
        return;
    }
    if args.iter().any(|x| x == "--test-hd") {
        let _ = fs::write("KuroSense-hd.txt", test_hd().unwrap_or_else(|e| e));
        return;
    }
    if args.iter().any(|x| x == "--probe") {
        let _ = fs::write("KuroSense-probe.txt", probe(false).unwrap_or_else(|e| e));
        return;
    }
    if args.iter().any(|x| x == "--diagnose") {
        let _ = fs::write("KuroSense-diagnostic.txt", diag());
        return;
    }
    if args.iter().any(|x| x == "--check-xbox") {
        let result = xbox::Xbox::connect().and_then(|mut x| x.update([0; 12]));
        let _ = fs::write("KuroSense-xbox.txt", format!("{result:?}"));
        return;
    }
    if args.iter().any(|a| a == "--status") {
        let _ = fs::write(
            "KuroSense-status.json",
            bridge::run("list", "")
                .unwrap_or_else(|e| json!({"error":e}))
                .to_string(),
        );
        return;
    }
    // Render fixtures bypass the live-instance lock and never access the controller.
    let _instance=if args.iter().any(|a|a.starts_with("--smoke")){None}else{
        match instance::Instance::normal(){
            Ok(Some(lock))=>Some(lock),
            Ok(None)=>{instance::already_running(args.iter().any(|a|a==lifecycle::START_HIDDEN_ARG));return;}
            Err(e)=>{let _=fs::write(dir().join("startup.log"),format!("Instance guard: {e}"));return;}
        }
    };
    if let Err(e) = ui::launch() {
        let _ = fs::write(dir().join("startup.log"), e.to_string());
    }
}
