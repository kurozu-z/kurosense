use super::*;
use crate::i18n::{self,Language};
use eframe::egui::{self, *};
use std::sync::mpsc::{Receiver, Sender};
#[path = "view.rs"]
mod view;
pub type Pair = [[u8; 4]; 2];
const DEFAULT: Pair = [[1, 2, 4, 20], [1, 2, 4, 20]];
const DEFAULT_COLOR: [u8; 3] = [186, 146, 255];

#[path = "ui_state.rs"]
mod state;
use state::*;
#[path = "ui_runtime.rs"]
mod runtime;
use runtime::*;
fn draft_lights(prefs: &Value) -> ([u8; 3], u8, Lighting) {
    let lighting = Lighting::from_json(&prefs["lighting"]);
    let color = serde_json::from_value(prefs["rgb"].clone()).ok()
        .or(lighting.rgb).unwrap_or(DEFAULT_COLOR);
    let players = prefs["playerMask"].as_u64().filter(|n| *n <= 31).map(|n| n as u8)
        .or(lighting.players).unwrap_or(4);
    (color, players, lighting)
}
fn profile_data(mut old: Value, fx: Pair, dead: u8, color: [u8; 3],
                players: u8, lighting: Lighting) -> Value {
    if !old.is_object() { old = json!({}); }
    old["fx"] = json!(fx);
    old["dead"] = json!(dead);
    old["rgb"] = json!(color);
    old["playerMask"] = json!(players);
    old["lighting"] = lighting.json();
    old
}

#[test]
fn lighting_profiles_distinguish_draft_and_manual_commit() {
    let old = json!({"rgb":[11,22,33],"unknown":"keep","fx":DEFAULT,"dead":11});
    let (rgb, players, light) = draft_lights(&old);
    assert_eq!((rgb, players), ([11,22,33], 4));
    assert!(!light.manual()); // Existing settings must not silently enable output.
    let approved = Lighting {rgb:Some([2,4,8]),players:Some(21),..Lighting::default()};
    let saved = profile_data(old,DEFAULT,11,[55,66,77],17,approved);
    assert_eq!(saved["unknown"], "keep");
    assert_eq!(draft_lights(&saved), ([55,66,77],17,approved));
    assert!(approved.manual());
    let game = profile_data(saved,DEFAULT,11,[55,66,77],17,Lighting::default());
    assert_eq!(draft_lights(&game), ([55,66,77],17,Lighting::default()));
    assert!(!Lighting::from_json(&json!({"rgb":[300,0,0],"players":32})).manual());
    assert_eq!(Lighting::from_json(&json!({"rgb":[0,0,0],"players":0})),
        Lighting {rgb:Some([0,0,0]),players:Some(0),..Lighting::default()});
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum XboxAction {
    Stop, Start, DetachUsb, RefreshUsb, Wait, MissingDriver, NoController,
}
fn usb_attached(status: &Value) -> bool {
    status["virtualUsb"] == true || status["devices"].as_array().is_some_and(|ds| {
        ds.iter().any(|d| d["registered"] == true || d["connected"] == true)
    })
}
fn usb_detach_target(status: &Value, selected: &Value) -> bool {
    (status["ready"] == true || status["admin"] == true)
        && (selected["registered"] == true || selected["connected"] == true)
        && selected["address"].as_str().is_some_and(bridge::address)
}
fn xbox_action(status: &Value, selected: &Value, xb: bool, online: bool, free: bool) -> XboxAction {
    if !free { XboxAction::Wait }
    else if xb { XboxAction::Stop }
    else if status["bus"].as_bool().is_none() || status["virtualUsb"].as_bool().is_none() {
        XboxAction::RefreshUsb
    } else if status["bus"] != true { XboxAction::MissingDriver }
    else if usb_attached(status) {
        if usb_detach_target(status, selected) { XboxAction::DetachUsb }
        else { XboxAction::RefreshUsb }
    } else if status["svc"] == 4 && status["ready"] != true && status["admin"] != true {
        XboxAction::RefreshUsb
    } else if !online { XboxAction::NoController }
    else { XboxAction::Start }
}

#[test]
fn xbox_switch_is_explicit_and_exclusive() {
    use XboxAction::*;
    let empty = Value::Null;
    let mut health = json!({"bus":true,"virtualUsb":false,"ready":true,"devices":[]});
    assert_eq!(xbox_action(&health,&empty,false,true,true),Start);
    assert_eq!(xbox_action(&health,&empty,false,false,true),NoController);
    assert_eq!(xbox_action(&health,&empty,false,true,false),Wait);
    assert_eq!(xbox_action(&empty,&empty,false,true,true),RefreshUsb);
    assert_eq!(xbox_action(&empty,&empty,true,false,false),Wait);
    assert_eq!(xbox_action(&empty,&empty,true,false,true),Stop);
    health["virtualUsb"] = json!(true);
    assert_eq!(xbox_action(&health,&empty,false,true,true),RefreshUsb);
    // A virtual USB target with no known pairing cannot be detached by guessing.
    let target = json!({"address":"01:02:03:04:05:06","registered":true});
    health["devices"] = json!([target.clone()]);
    health["admin"] = json!(true);
    health["ready"] = json!(false);
    assert_eq!(xbox_action(&health,&target,false,true,true),DetachUsb);
    health["virtualUsb"] = json!(false);
    // Saved vDS registration can reconnect; it must still be detached explicitly.
    assert_eq!(xbox_action(&health,&target,false,true,true),DetachUsb);
    health["devices"] = json!([{"connected":true}]);
    assert_eq!(xbox_action(&health,&empty,false,true,true),RefreshUsb);
    health["devices"] = json!([]);
    assert_eq!(xbox_action(&health,&empty,false,true,true),Start);
    health["bus"] = json!(false);
    assert_eq!(xbox_action(&health,&empty,false,true,true),MissingDriver);
}
#[derive(Clone, Copy, Default, Debug, PartialEq, Eq)]
enum PollMode {
    #[default]
    Idle,
    Silent,
    Explicit,
}
#[derive(Debug, PartialEq, Eq)]
enum ConnectionAction {
    Usb { op: String, address: String },
    Xbox(bool),
    Emulation(String),
}
#[derive(Default)]
struct BridgeGate {
    mode: PollMode,
    queued: Option<ConnectionAction>,
}
impl BridgeGate {
    fn blocks_controls(&self) -> bool {
        self.mode == PollMode::Explicit || self.queued.is_some()
    }
    fn begin_silent(&mut self) -> bool {
        if self.mode != PollMode::Idle || self.queued.is_some() { return false; }
        self.mode = PollMode::Silent;
        true
    }
    // A Refresh click during an automatic poll joins the existing request.
    fn begin_explicit(&mut self) -> bool {
        match self.mode {
            PollMode::Idle => { self.mode = PollMode::Explicit; true }
            PollMode::Silent if self.queued.is_none() => { self.mode = PollMode::Explicit; false }
            _ => false,
        }
    }
    // Fresh status before changing modes. Stopping an Xbox pad is safe immediately
    // when no poll is pending; all other mode changes join or start one list read.
    // Return (ready operation, need to launch a list read).
    fn schedule(&mut self, action: ConnectionAction) -> (Option<ConnectionAction>, bool) {
        if self.blocks_controls() { return (None,false); }
        if self.mode == PollMode::Silent {
            self.queued = Some(action);
            (None,false)
        } else if (matches!(&action,ConnectionAction::Xbox(false)) || matches!(&action,ConnectionAction::Emulation(mode) if mode=="none")) {
            (Some(action),false)
        } else {
            self.mode = PollMode::Silent;
            self.queued = Some(action);
            (None,true)
        }
    }
    fn complete(&mut self, usable: bool) -> Option<ConnectionAction> {
        self.mode = PollMode::Idle;
        self.queued.take().filter(|_| usable)
    }
}
fn usable_health(health: &Value) -> bool {
    health["bus"].as_bool().is_some()
        && health["virtualUsb"].as_bool().is_some()
        && !(health["svc"] == 4 && health["ready"] != true && health["admin"] != true)
}

#[test]
fn silent_poll_never_flickers_and_serializes_explicit_actions() {
    use ConnectionAction::*;
    use XboxAction::*;
    let health = json!({"bus":true,"virtualUsb":false,"ready":true,"devices":[]});
    let mut g = BridgeGate::default();
    for _ in 0..10 {
        assert!(g.begin_silent());
        assert!(!g.begin_silent()); // Exactly one background call.
        assert!(!g.blocks_controls());
        assert_eq!(xbox_action(&health,&Value::Null,false,true,!g.blocks_controls()), Start);
        assert!(g.complete(true).is_none());
        assert!(!g.blocks_controls());
    }
    assert!(g.begin_silent());
    assert!(!g.begin_explicit()); // Join the existing list request without launching another.
    assert!(g.blocks_controls());
    assert!(g.complete(true).is_none());
    assert!(g.begin_silent());
    let detach = Usb { op:"detach".into(), address:"01:02:03:04:05:06".into() };
    assert_eq!(g.schedule(detach),(None,false));
    assert!(g.blocks_controls());
    assert_eq!(g.schedule(Xbox(true)),(None,false)); // No second operation can replace it.
    assert!(!g.begin_silent());
    assert!(matches!(g.complete(true),Some(Usb{op,..}) if op == "detach"));
    assert!(!g.blocks_controls());
    assert!(g.begin_silent());
    assert_eq!(g.schedule(Xbox(true)),(None,false));
    assert!(g.complete(false).is_none()); // Do not execute an action against stale status.
    assert!(!g.blocks_controls());
        // The old good snapshot can still paint Start after the failed poll, but a
    // later click must launch a new list request, never act on that old snapshot.
    assert_eq!(xbox_action(&health,&Value::Null,false,true,!g.blocks_controls()),Start);
    assert_eq!(g.schedule(Xbox(true)),(None,true));
    assert!(g.blocks_controls());
    assert!(g.complete(false).is_none());
    assert_eq!(g.schedule(Xbox(true)),(None,true));
    assert_eq!(g.complete(true),Some(Xbox(true)));
    assert_eq!(g.schedule(Xbox(false)),(Some(Xbox(false)),false));
    assert!(usable_health(&health));
    assert!(!usable_health(&json!({"bus":true,"virtualUsb":false,"svc":4})));
    assert!(usable_health(&json!({"bus":true,"virtualUsb":false,"svc":4,"admin":true})));
}
fn app_icon() -> IconData {
    let rgba = image::load_from_memory_with_format(
        include_bytes!("../assets/icon/KuroSense-window.png"),
        image::ImageFormat::Png,
    ).expect("embedded KuroSense icon must be a valid PNG").to_rgba8();
    IconData { width: rgba.width(), height: rgba.height(), rgba: rgba.into_raw() }
}
#[test]
fn approved_brand_icon_is_valid_rgba() {
    let icon = app_icon();
    assert_eq!((icon.width,icon.height),(128,128));
    assert_eq!(icon.rgba.len(),128*128*4);
    assert_eq!(icon.rgba[3],0);
    assert!(icon.rgba.chunks_exact(4).any(|p|p[3]==255));
}
pub fn launch() -> eframe::Result<()> {
    let test = std::env::args().any(|a| matches!(a.as_str(), "--smoke" | "--smoke-connection" | "--smoke-input" | "--smoke-advanced" | "--smoke-ru" | "--smoke-idle" | "--smoke-idle-baseline"));
    let options = eframe::NativeOptions {
        viewport: ViewportBuilder::default()
            .with_title("KuroSense")
            .with_inner_size([1040., 684.])
            .with_min_inner_size([800., 535.])
            .with_icon(app_icon())
            .with_decorations(false)
            .with_active(!test)
            .with_transparent(true),
        centered: true,
        dithering: false,
        depth_buffer: 24,
        multisampling: 4,
        renderer: eframe::Renderer::Glow,
        ..Default::default()
    };
    eframe::run_native(
        "KuroSense",
        options,
        Box::new(move |cc| Ok(Box::new(App::new(&cc.egui_ctx, test)))),
    )
}
struct App {
    model: crate::motion::ModelCache,
    brand: TextureHandle,
    audio_busy: bool,
    tx: Sender<Value>,
    rx: Receiver<Value>,
    reply: Sender<Value>,
    worker: Option<thread::JoinHandle<()>>,
    page: usize,
    frame: Value,
    status: Value,
    last: Instant,
    poll: Instant,
    gate: BridgeGate,
    emulation_pending: Option<String>,
    waiting: Option<(String, String)>,
    sel: String,
    message: String,
    until: Instant,
    preset: usize,
    custom: Pair,
    fx: Pair,
    dead: u8,
    color: [u8; 3],
    player_mask: u8,
    lighting: Lighting,
    adv: Advanced,
    rt: RuntimeUi,
    language: Language,
    cadence: UiCadence,
    idle_smoke: bool,
    idle_baseline: bool,
    idle_frames: u64,
    smoke: bool,
    connection_smoke: bool,
    input_smoke: bool,
    advanced_smoke: bool,
    shot: usize,
    sent: bool,
    paused: bool,
}
impl App {
    fn new(ctx: &Context, smoke: bool) -> Self {
        let mut fonts = FontDefinitions::default();
        for (name, file) in [("normal", "segoeui.ttf"), ("bold", "seguisb.ttf")] {
            if let Ok(bytes) = fs::read(PathBuf::from(r"C:\Windows\Fonts").join(file)) {
                fonts
                    .font_data
                    .insert(name.into(), FontData::from_owned(bytes).into());
                let fam = if name == "normal" {
                    FontFamily::Proportional
                } else {
                    FontFamily::Name("bold".into())
                };
                let mut names = fonts.families[&FontFamily::Proportional].clone();
                names.insert(0, name.into());
                fonts.families.insert(fam, names);
            }
        }
        if !fonts
            .families
            .contains_key(&FontFamily::Name("bold".into()))
        {
            fonts.families.insert(
                FontFamily::Name("bold".into()),
                fonts.families[&FontFamily::Proportional].clone(),
            );
        }
        ctx.set_fonts(fonts);
        let connection_smoke = std::env::args().any(|a| a == "--smoke-connection");
        let input_smoke = std::env::args().any(|a| a == "--smoke-input");
        let advanced_smoke=std::env::args().any(|a|a=="--smoke-advanced");
        let idle_baseline=std::env::args().any(|a|a=="--smoke-idle-baseline");
        let idle_smoke=idle_baseline||std::env::args().any(|a|a=="--smoke-idle");
        let isolated = smoke;
        let prefs: Value = if isolated { Value::Null } else {
            fs::read(dir().join("profiles.json")).ok()
                .and_then(|v| serde_json::from_slice(&v).ok()).unwrap_or_default()
        };
        let language=if smoke&&std::env::args().any(|a|a=="--smoke-ru"){Language::Russian}else{Language::from_code(prefs["language"].as_str())};
        i18n::set(language);
        let saved = serde_json::from_value::<Pair>(prefs["fx"].clone()).unwrap_or(DEFAULT);
        let (color, player_mask, lighting) = draft_lights(&prefs);
        let (tx, cmd) = mpsc::channel();
        let (reply, rx) = mpsc::channel();
        let p = Proxy(reply.clone());
        let handle = if isolated { None } else { Some(thread::spawn(move || worker(cmd, p))) };
        let now = Instant::now();
        let icon = app_icon();
        let brand = ctx.load_texture("kurosense-brand",
            ColorImage::from_rgba_unmultiplied([icon.width as usize,icon.height as usize], &icon.rgba),
            TextureOptions::LINEAR);
        let mut app = Self {
            brand,
            model: Default::default(),
            audio_busy: false,
            tx,
            rx,
            reply,
            worker: handle,
            page: if connection_smoke { 2 } else { 0 },
            frame: Value::Null,
            status: Value::Null,
            last: now,
            poll: now,
            gate: BridgeGate::default(),
            emulation_pending: None,
            waiting: None,
            sel: String::new(),
            message: String::new(),
            until: now,
            preset: 0,
            custom: saved,
            fx: saved,
            dead: prefs["dead"].as_u64().unwrap_or(10).min(45) as u8,
            color,
            player_mask,
            lighting,
            adv: Advanced::load(&prefs,color,player_mask,lighting),
            rt: RuntimeUi::new(ctx,smoke,&prefs),
            language,
            cadence:UiCadence::default(),
            idle_smoke,
            idle_baseline,
            idle_frames:0,
            smoke,
            connection_smoke,
            input_smoke,
            advanced_smoke,
            shot: 0,
            sent: false,
            paused: false,
        };
        if connection_smoke {
            // Isolated UI fixture: no HID, vDS, audio, or user profile access.
            app.sel = "01:02:03:04:05:06".into();
            app.frame = json!({"online":true,"bt":false,"xb":false,"state":{"battery":80}});
            app.status = json!({"installed":true,"svc":4,"bus":true,"ready":true,
                "virtualUsb":true,"usb":true,"speaker":false,"devices":[
                    {"name":"DualSense","address":app.sel,"registered":true,"connected":true}
                ]});
        } else if input_smoke||idle_smoke {
            app.input_fixture();
        } else if advanced_smoke {
            app.advanced_fixture();
        } else {
            // The named/default profile is applied only after the selected physical identity
            // is known. Never send old global settings to an unrelated second controller.
            if !smoke {app.send(json!({"op":"idle-config","minutes":app.rt.prefs.idle_minutes}));}
            app.poll_status();
        }
        app
    }
    fn advanced_fixture(&mut self){
        if self.shot==0{
            let _=self.rt.profiles.store.create(i18n::tr("Гонки").as_ref(),json!({}));
            let _=self.rt.profiles.store.create(i18n::tr("Экшен").as_ref(),json!({}));
        }
        self.page=match self.shot{0|1|2=>5,3=>6,4=>7,5=>8,6=>2,_=>3};
        self.adv.audio_tab=if self.shot==2{1}else{0};
        self.adv.diag_tab=if self.shot>=7{1}else{0};
        self.adv.haptic.source="fixture-source".into();
        self.adv.haptic.mode=if self.shot==1{"rumble".into()}else{"hd".into()};
        self.adv.audio_status=json!({"running":false,"sources":[{"id":"fixture-source","name":i18n::tr("Динамики Windows (тест)").into_owned()}],"targets":[]});
        self.adv.device_roster=json!({"selected_device":"ds5-010203040506","devices":[
            {"id":"ds5-010203040506","label":"DualSense","bt":true,"stable":true,"virtual_usb":false},
            {"id":"edge-0a0b0c0d0e0f","label":"DualSense Edge","bt":false,"edge":true,"stable":true,"virtual_usb":false}]});
        self.frame=json!({"online":true,"bt":true,"writable":false,"emulation":"none","state":{"battery":80},
            "telemetry":{"hz":248.9,"mean_ms":4.02,"jitter_ms":0.74,"p95_ms":5.16,"samples":128,"age_ms":2,"gaps":1,"bt_signal":-41,"idle_seconds":12,"idle_supported":true}});
        self.status=json!({"bus":true,"ready":true,"installed":true,"svc":4,"virtualUsb":false,"devices":[]});
        if self.shot==6&&std::env::args().any(|a|matches!(a.as_str(),"--smoke-dropdown-physical"|"--smoke-dropdown-vds")){
            let names=["DualSense","DualSense","DualSense Edge","DualSense - living room USB audio and controller endpoint with a long friendly name","DualSense - office","DualSense - travel","DualSense Edge - guest","DualSense - spare","DualSense - virtual USB"];
            let physical=names.iter().enumerate().map(|(i,name)|json!({
                "id":format!("ds5-fixture-{i:03}"),"label":name,"bt":i!=3&&i!=8,"stable":true,"virtual_usb":i==8
            })).collect::<Vec<_>>();
            let pairs=names.iter().take(8).enumerate().map(|(i,name)|json!({
                "name":name,"address":format!("01:02:03:04:05:{i:02X}"),"registered":false,"connected":false
            })).collect::<Vec<_>>();
            self.adv.device_roster=json!({"selected_device":"ds5-fixture-001","devices":physical});
            self.sel="01:02:03:04:05:01".into();
            self.status["devices"]=json!(pairs);
        }
    }
    fn input_fixture(&mut self) {
        // Native renderer smoke; no real controller, bridge, audio, or profile.
        let a = json!({"id":41,"x":420,"y":280});
        let b = json!({"id":47,"x":1480,"y":820});
        let (page, hat, contacts) = match self.shot {
            0 => (0, 8, json!([null,null])),
            1 => (0, 1, json!([a,b])),
            2 => (3, 1, json!([b,a])),
            3 => (0, 8, json!([b,null])),
            4 => (3, 8, json!([null,null])),
            5 => (0, 8, json!([{"id":51,"x":960,"y":540},{"id":52,"x":960,"y":540}])),
            _ => (0, 8, json!([null,null])),
        };
        self.page = page;
        self.color = if self.shot >= 6 { [118,162,255] } else { DEFAULT_COLOR };
        self.player_mask = if self.shot >= 6 { 21 } else { 4 };
        self.lighting = if self.shot == 6 { self.draft_lighting() } else { Lighting::default() };
        self.frame = json!({"online":true,"bt":false,"writable":false,"xb":false,
            "state":{"battery":80,"keys":[hat,0,0],"axes":[128,128,128,128],
            "lt":0,"rt":0,"touches":contacts}});
        self.status = json!({"ready":true,"installed":true,"svc":4,"speaker":false,"mic":false});
    }
    fn send(&self, mut v: Value) {
        if self.smoke{return;}
        if matches!(v["op"].as_str().unwrap_or(""),"dead"|"fx"|"reset"|"color"|"player-leds"|"lighting-restore"|"lights-game"|"feedback-restore"|"buzz"|"hd"|"center"|"emulation"|"audio-start")
            && v.get("device_id").is_none(){
            if let Some(id)=self.physical_selected(){if self.frame["device_id"]!=id {return;} v["device_id"]=json!(id);}else{return;}
        }
        let _=self.tx.send(v);
    }
    fn change_language(&mut self,language:Language){
        if self.language==language{return;}
        let old=self.language;
        let before=i18n::tr("По умолчанию").into_owned();
        self.language=language;
        i18n::set(language);
        if !self.smoke {
            if let Err(e)=self.persist_profile(){self.language=old;i18n::set(old);self.note(e);return;}
            self.rebuild_tray_language();
        }
        if self.rt.profiles.selected=="default"&&self.rt.profiles.name==before
            && self.rt.profiles.store.get("default").is_some_and(|p|p.name=="По умолчанию"){
            self.rt.profiles.name=i18n::tr("По умолчанию").into_owned();
        }
        self.note("Язык изменён");
    }
    fn note(&mut self, msg: impl ToString) {
        self.message = msg.to_string();
        self.until = Instant::now() + Duration::from_secs(4)
    }
    fn persist_profile(&self) -> std::io::Result<()> {
        // Never resolve or modify the real profile from a visual fixture.
        if self.smoke { return Ok(()); }
        let path = dir().join("profiles.json");
        let old = fs::read(&path).ok().and_then(|v|serde_json::from_slice(&v).ok())
            .unwrap_or_default();
        let global=self.rt.profiles.active==self.rt.profiles.store.manual_id();
        let mut content=if global||self.selected_stable_id().is_none(){
            let mut value=profile_data(old,self.custom,self.dead,self.color,self.player_mask,self.lighting);
            value["lightingDraft"]=self.draft_lighting().json();
            value["feedback"]=self.adv.feedback_applied.json();
            value["audioHaptics"]=self.adv.haptic.command("audio-config");
            value
        }else if old.is_object(){old}else{json!({})};
        content["language"]=json!(self.language.code());
        content["voiceOptIn"]=json!(self.rt.voice_opt_in);
        content["voiceLocale"]=json!(if self.rt.voice_locale==1{"ru-RU"}else{"en-US"});
        let temp = path.with_extension(format!("{}.tmp",std::process::id()));
        fs::write(&temp,content.to_string())?;
        // Same-directory replace keeps a failed save from truncating the old profile.
        fs::rename(temp,path)
    }
    fn save(&mut self) {
        if self.smoke { return; }
        self.custom = self.fx;
        self.preset = 0;
        match self.persist_profile() {
            Ok(_) => {self.sync_active_profile();self.note("Профиль сохранён");},
            Err(e) => self.note(e),
        }
    }
    fn remember_light_selection(&mut self) {
        if let Err(e)=self.persist_profile(){self.note(e);}else{self.sync_active_profile();}
    }
    fn draft_lighting(&self) -> Lighting {
        Lighting {rgb:self.adv.light_draft.rgb.map(|_|self.color),
            players:self.adv.light_draft.players.map(|_|self.player_mask),..self.adv.light_draft}
    }
    fn apply_lighting(&mut self) {
        if self.smoke { return; }
        let previous = self.lighting;
        self.lighting = self.draft_lighting();
        if let Err(e) = self.persist_profile() {
            self.lighting = previous;
            self.note(e);
            return;
        }
        self.sync_active_profile();self.send(json!({"op":"lighting-restore","lighting":self.lighting.json()}));
    }
    fn release_lighting(&mut self) {
        if self.smoke { return; }
        self.lighting = Lighting::default();
        self.send(json!({"op":"lights-game"}));
        if let Err(e)=self.persist_profile(){self.note(e);}else{self.sync_active_profile();}
    }
    fn apply_feedback(&mut self, feedback: Feedback) {
        if self.smoke {return;}
        let previous=self.adv.feedback_applied;
        self.adv.feedback_applied=feedback;
        if let Err(e)=self.persist_profile(){self.adv.feedback_applied=previous;self.note(e);return;}
        self.sync_active_profile();self.send(json!({"op":"feedback-restore","feedback":feedback.json()}));
    }
    fn audio_command(&mut self,op:&str) {
        if self.smoke || self.adv.audio_pending {return;}
        if op=="audio-start" && (self.hd_test_active() || !self.adv.haptic.valid(&self.adv.audio_status) || self.operation_busy() || self.emulation()!="none" ||
            (self.adv.haptic.mode=="rumble"&&(self.frame["online"]!=true||self.frame["writable"]!=true||self.selected_virtual_usb()))) {return;}
        if op=="audio-calibrate"&&(!self.adv.running()||self.adv.audio_status["adaptive"]!=true){return;}
        if op=="audio-config" && !self.adv.running(){return;}
        if op=="audio-stop" && !self.adv.running(){return;}
        self.adv.audio_pending=true;
        self.send(self.adv.haptic.command(op));
        if matches!(op,"audio-start"|"audio-config"){if let Err(e)=self.persist_profile(){self.note(e);}else{self.sync_active_profile();}}
    }
    fn devices(&self) -> &[Value] {
        self.status["devices"]
            .as_array()
            .map(Vec::as_slice)
            .unwrap_or(&[])
    }
    fn attached(&self) -> bool {
        usb_attached(&self.status)
    }
    fn active(&self) -> bool {
        self.status["virtualUsb"] == true || self.devices().iter().any(|v| v["connected"] == true)
    }
    fn selected(&self) -> Value {
        self.devices()
            .iter()
            .find(|v| v["address"] == self.sel)
            .cloned()
            .unwrap_or_default()
    }
    fn emulation(&self)->&str {
        self.frame["emulation"].as_str().unwrap_or(if self.frame["xb"]==true{"xbox"}else{"none"})
    }
    fn emulation_allowed(&self)->bool {
        if self.status["bus"]!=true||self.frame["online"]!=true||self.operation_busy(){return false;}
        if let Some(id)=self.physical_selected(){
            let usb=self.physical_devices().iter().find(|d|d["id"]==id).is_some_and(|d|d["virtual_usb"]==true);
            io::vigem_allowed_id(id,usb,&self.status)
        }else{
            xbox_action(&self.status,&self.selected(),false,true,true)==XboxAction::Start
        }
    }
    fn physical_devices(&self)->&[Value] {
        self.adv.device_roster["devices"].as_array().map(Vec::as_slice).unwrap_or(&[])
    }
    fn physical_selected(&self)->Option<&str> {
        self.adv.device_roster["selected_device"].as_str().or_else(||self.frame["device_id"].as_str())
    }
    fn select_physical(&self,id:&str) {
        if !self.operation_busy() && !self.adv.running()
            && self.physical_devices().iter().any(|d|d["id"]==id) {
            self.send(json!({"op":"select-device","id":id}));
        }
    }
    fn operation_busy(&self) -> bool {
        self.gate.blocks_controls() || self.waiting.is_some() || self.paused || self.emulation_pending.is_some()
    }
    fn poll_status(&mut self) {
        if !self.smoke && !self.operation_busy() && self.gate.begin_silent() {
            self.launch_refresh("list", "");
        }
    }
    fn refresh(&mut self, op: &str, addr: &str) {
        if self.smoke { return; }
        if op != "list" && self.gate.mode != PollMode::Idle { return; }
        if self.gate.begin_explicit() {
            self.launch_refresh(op, addr);
        }
    }
    fn launch_refresh(&mut self, op: &str, addr: &str) {
        self.poll = Instant::now();
        let q = self.reply.clone();
        let cmd = op.to_owned();
        let mac = addr.to_owned();
        thread::spawn(move || {
            let result = bridge::run(&cmd, &mac);
            let r = match result {
                Ok(s) => json!({"health":s,"command":cmd}),
                Err(e) => json!({"failure":e,"command":cmd}),
            };
            let _ = q.send(r);
        });
    }
    fn change(&mut self, op: &str) {
        self.request_operation(ConnectionAction::Usb {op:op.into(),address:self.sel.clone()});
    }
    fn request_operation(&mut self, action: ConnectionAction) {
        if self.smoke || self.operation_busy() || self.audio_busy || self.adv.running() { return; }
        let (ready, needs_poll) = self.gate.schedule(action);
        if needs_poll { self.launch_refresh("list", ""); }
        if let Some(action) = ready {
            self.perform_operation(action);
        }
    }
    fn perform_operation(&mut self, action: ConnectionAction) {
        match action {
            ConnectionAction::Usb { op, address } => {
                if self.emulation() != "none" || self.emulation_pending.is_some() {
                    self.note("Сначала отключи Xbox");
                    return;
                }
                let target = self.devices().iter().find(|d| d["address"] == address)
                    .cloned().unwrap_or_default();
                let valid = if op == "detach" {
                    usb_detach_target(&self.status, &target)
                } else {
                    op == "attach" && !self.attached() && !target.is_null()
                        && bridge::address(&address)
                        && (self.status["ready"] == true || self.status["admin"] == true)
                };
                if !valid {
                    self.note("Состояние USB изменилось. Обнови список устройств.");
                    return;
                }
                self.waiting = Some((op,address));
                self.send(json!({"op":"pause"}));
            }
            ConnectionAction::Xbox(on) => self.perform_emulation(if on {"xbox"} else {"none"}),
            ConnectionAction::Emulation(mode) => self.perform_emulation(&mode),
        }
    }
    fn perform_emulation(&mut self, mode:&str) {
        if !matches!(mode,"none"|"xbox"|"ds4") || self.adv.running() || self.smoke {return;}
        let current=self.emulation();
        if current==mode{return;}
        if mode!="none" && (current!="none" || !self.emulation_allowed()) {
            self.note("Сначала проверь драйвер и отключи другой виртуальный режим.");
            return;
        }
        self.emulation_pending=Some(mode.to_owned());
        self.send(json!({"op":"emulation","mode":mode,"dead":self.dead}));
    }
    fn hd_test_active(&self)->bool {self.frame["hd_test"]["running"]==true}
    fn hd_test_progress(&self)->String{
        let test=&self.frame["hd_test"];
        format!("{} {}/{}",i18n::tr("HD-пакеты:"),test["sent"].as_u64().unwrap_or(0),test["total"].as_u64().unwrap_or(0))
    }
    fn usb_audio_test_available(&self)->bool{
        // The native audio probe can only safely pick a unique active Sony
        // quad output. Also require its only possible physical owner to be
        // the controller selected here, rather than a second BT controller.
        let Some(id)=self.physical_selected()else{return false};
        if self.frame["online"]!=true||self.frame["bt"]!=false||self.frame["device_id"]!=id||self.status["speaker"]!=true{return false;}
        let mut wired=self.physical_devices().iter().filter(|d|d["bt"]==false||d["virtual_usb"]==true);
        wired.next().is_some_and(|d|d["id"]==id)&&wired.next().is_none()
    }
    fn audio(&mut self, speaker: bool) {
        if self.audio_busy || self.operation_busy() || self.smoke || self.adv.running() || self.hd_test_active() {
            return;
        }
        if !self.usb_audio_test_available(){self.note("Для аудиотеста нужен один выбранный USB/vDS-контроллер.");return;}
        self.audio_busy = true;
        let gain=if speaker{self.adv.feedback_applied.speaker.unwrap_or(100)}else{self.adv.feedback_applied.hd_gain};
        let sender = self.reply.clone();
        thread::spawn(move || {
            let msg = match crate::audio::test_with_gain(speaker,gain) {
                Ok(()) => if speaker {
                    "Сигнал динамика отправлен. Проверь звук."
                } else {
                    "HD-сигнал отправлен. Проверь отдачу слева и справа."
                }
                .to_string(),
                Err(e) => e,
            };
            let _ = sender.send(json!({"audio":true,"note":msg}));
        });
    }
    fn receive(&mut self) {
        while let Ok(v) = self.rx.try_recv() {
            if let Some(a) = v.get("audio_haptics") {
                self.adv.audio_status=a.clone();
                self.adv.audio_pending=false;
            }
            if v.get("devices").is_some() || v.get("selected_device").is_some() {
                if !self.adv.device_roster.is_object(){self.adv.device_roster=json!({});}
                if let Some(devices)=v.get("devices"){self.adv.device_roster["devices"]=devices.clone();}
                if let Some(selected)=v.get("selected_device"){self.adv.device_roster["selected_device"]=selected.clone();}
            }
            if v["audio"] == true {
                self.audio_busy = false
            }
            if v["paused"] == true {
                self.paused = true;
                if let Some((op, m)) = self.waiting.take() {
                    self.refresh(&op, &m)
                }
            }
            if v.get("online").is_some() {
                let mode=v["emulation"].as_str().unwrap_or(if v["xb"]==true{"xbox"}else{"none"});
                if self.emulation_pending.as_ref().is_some_and(|want| mode==want || (v["online"]==false && mode=="none")) {
                    self.emulation_pending=None;
                }
                self.frame = v;
                continue;
            }
            if let Some(msg) = v["note"].as_str() {
                if msg.starts_with("Xbox: ") || v.get("emulation_error").is_some() { self.emulation_pending = None; }
                self.note(msg)
            }
            if v.get("command").is_some() {
                let silent = self.gate.mode == PollMode::Silent;
                let had_queued = self.gate.queued.is_some();
                let old = self.active();
                let usable = v.get("health").is_some_and(usable_health);
                let queued = self.gate.complete(usable);
                if !usable && (!silent || had_queued) {
                    let message = v["failure"].as_str().or_else(||v["health"]["problem"].as_str())
                        .unwrap_or("Не удалось подтвердить состояние подключения.");
                    self.note(message);
                }
                // A transient silent list failure is not a disconnection.
                if let Some(health) = v.get("health").filter(|_| usable || !silent || self.status.is_null()) {
                    self.status = health.clone();
                    if self.selected().is_null() {
                        self.sel = self
                            .devices()
                            .first()
                            .and_then(|d| d["address"].as_str())
                            .unwrap_or("")
                            .to_owned()
                    }
                    if v["command"] == "attach" {
                        self.note("Привязка сохранена. Ожидаю виртуальный USB…")
                    }
                    if v["command"] == "detach" {
                        self.note(if self.attached() {
                            "Жду отключения USB…"
                        } else {
                            "Мост отключён"
                        })
                    }
                }
                if self.paused || old != self.active() {
                    self.send(json!({"op":"rescan","usb":self.active()}));
                    self.paused = false;
                }
                if let Some(action) = queued {
                    self.perform_operation(action);
                }
            }
        }
        if !self.operation_busy() && self.gate.mode == PollMode::Idle
            && self.poll.elapsed()
                > Duration::from_secs(if self.page == 2 || self.attached() {
                    3
                } else {
                    8
                })
        {
            self.poll_status()
        }
    }
}
impl Drop for App {
    fn drop(&mut self) {
        self.send(json!({"op":"exit"}));
        if let Some(w) = self.worker.take() {
            let _ = w.join();
        }
    }
}
impl eframe::App for App {
    fn on_exit(&mut self,gl:Option<&eframe::glow::Context>){if let Some(g)=gl{self.model.close(g)}}
    fn clear_color(&self, _: &Visuals) -> [f32; 4] {
        [0.; 4]
    }
    fn update(&mut self, ctx: &Context, frame: &mut eframe::Frame) {
        i18n::set(self.language);
        self.receive();
        self.runtime_tick(ctx,frame);
        if self.idle_smoke&&self.last.elapsed()>=Duration::from_secs(8){
            if !self.sent{
                let _=fs::write("idle-render-report.json",json!({"baseline":self.idle_baseline,"frames":self.idle_frames,
                    "elapsed_ms":self.last.elapsed().as_millis() as u64}).to_string());
                self.sent=true;
            }
            ctx.send_viewport_cmd(ViewportCommand::Close);
            return;
        }
        if self.smoke&&!self.idle_smoke {
            for e in ctx.input(|i| i.events.clone()) {
                if let Event::Screenshot { image, .. } = e {
                    let bytes: Vec<u8> = image
                        .pixels
                        .iter()
                        .flat_map(|p| p.to_srgba_unmultiplied())
                        .collect();
                    let _ = image::save_buffer(
                        format!("{}-{}.png", if self.connection_smoke {"connection"} else if self.input_smoke {"input"} else if self.advanced_smoke {"advanced"} else {"sense"},self.shot),
                        &bytes,
                        image.width() as u32,
                        image.height() as u32,
                        image::ColorType::Rgba8,
                    );
                    self.shot += 1;
                    self.sent = false;
                    if self.input_smoke {self.input_fixture();} else if self.advanced_smoke {self.advanced_fixture();} else if !self.connection_smoke { self.page = self.shot.min(4); }
                    self.last = Instant::now();
                    if self.shot >= if self.connection_smoke||self.input_smoke||self.advanced_smoke {8} else {5} {
                        ctx.send_viewport_cmd(ViewportCommand::Close)
                    }
                }
            }
            if self.connection_smoke {
                // 0 baseline, 1-2 in flight, 3 finished; repeat 4-6.
                // 7 explicit refresh intentionally disables the controls.
                match self.shot {
                    1 | 4 => { self.gate.begin_silent(); }
                    3 | 6 => { self.gate.complete(true); }
                    7 => { self.gate.begin_explicit(); }
                    _ => {}
                }
            }
            if self.last.elapsed() > Duration::from_millis(450) && !self.sent {
                ctx.send_viewport_cmd(ViewportCommand::Screenshot(Default::default()));
                self.sent = true;
            }
        }
        // A minimized or tray-hidden window still processes actor, auto-profile and
        // tray events above, but no longer constructs controller meshes or UI shapes.
        let hidden=!self.smoke&&(self.hidden_for_render()||ctx.input(|i|i.viewport().minimized==Some(true)));
        if hidden{
            ctx.request_repaint_after(Duration::from_millis(if self.rt.voice.is_some(){80}else{450}));
            return;
        }
        let now=Instant::now();
        self.cadence.observe(&self.frame,now);
        CentralPanel::default()
            .frame(egui::Frame::NONE)
            .show(ctx, |ui| self.paint(ui));
        if self.idle_smoke {self.idle_frames+=1;}
        let delay=if self.idle_baseline||(self.smoke&&!self.idle_smoke){Duration::from_millis(32)}
            else{self.cadence.delay(self.page,self.adv.diag_tab,self.rt.voice.is_some(),
                self.operation_busy()||self.adv.audio_pending||self.audio_busy,self.adv.running(),now)};
        ctx.request_repaint_after(delay);
    }
}