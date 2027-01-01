
use super::*;
use crate::{profiles::{ProfileStore,GameWatcher,Selector,SelectionSource},lifecycle::{Preferences,Tray,TrayEvent,AutorunStatus},voice::{VoiceSession,VoiceAction}};
use std::collections::BTreeSet;

pub(super) fn display_profile_name(id:&str,name:&str)->String{
    if id=="default"&&name=="По умолчанию"{i18n::tr(name).into_owned()}else{name.to_owned()}
}
pub(super) struct ProfileUi {
    pub store:ProfileStore,
    pub selected:String,
    pub active:String,
    pub source:String,
    pub name:String,
    pub game_path:String,
    pub manual_fx:bool,
    pub delete_armed:bool,
    pub offset:usize,
    pub game_offset:usize,
    pub writable:bool,
    pub issue:String,
    selector:Selector,
    watcher:Option<GameWatcher>,
    running:BTreeSet<String>,
    last_device:Option<String>,
    pending:bool,
}
impl ProfileUi {
    fn new(ctx:&Context,smoke:bool)->Self{
        let (store,issue,writable)=if smoke{(ProfileStore::default(),String::new(),true)}else{
            match ProfileStore::load(&dir()){Ok(s)=>(s,String::new(),true),Err(e)=>(ProfileStore::default(),e,false)}
        };
        let active=store.manual_id().to_owned();
        let mut watcher=if smoke{None}else{let ctx=ctx.clone();Some(GameWatcher::with_wake(move||ctx.request_repaint()))};
        if let Some(w)=watcher.as_mut(){w.set_paths(store.game_paths());}
        let name=store.get(&active).map(|p|display_profile_name(&p.id,&p.name)).unwrap_or_default();
        Self{store,selected:active.clone(),active,source:"Вручную".into(),name,game_path:String::new(),
            manual_fx:false,delete_armed:false,offset:0,game_offset:0,writable,issue,selector:Selector::default(),watcher,running:BTreeSet::new(),last_device:None,pending:false}
    }
}
pub(super) struct RuntimeUi {
    pub profiles:ProfileUi,
    pub prefs:Preferences,
    pub prefs_draft:Preferences,
    pub idle_enabled:bool,
    pub idle_draft:u8,
    pub autorun:Option<AutorunStatus>,
    pub voice_opt_in:bool,
    pub voice_locale:usize,
    pub voice_note:String,
    pub voice_held:bool,
    pub voice:Option<VoiceSession>,
    tray:Option<Tray>,
    tray_failed:bool,
    hidden:bool,
    tray_exit:bool,
    startup_hidden:bool,
    last_restore:Instant,
    last_profile_tick:Instant,
}
impl RuntimeUi {
    pub fn new(ctx:&Context,smoke:bool,prefs:&Value)->Self{
        let lifecycle=if smoke{Ok(Preferences::default())}else{Preferences::load(&dir())};
        let setting=lifecycle.unwrap_or_default();
        let autorun=if smoke{Some(AutorunStatus::Disabled)}else{std::env::current_exe().ok().and_then(|p|crate::lifecycle::autorun_status(&p).ok())};
        Self{profiles:ProfileUi::new(ctx,smoke),prefs:setting.clone(),prefs_draft:setting.clone(),
            idle_enabled:setting.idle_minutes.is_some(),idle_draft:setting.idle_minutes.unwrap_or(15) as u8,
            autorun,voice_opt_in:!smoke&&prefs["voiceOptIn"]==true,voice_locale:if prefs["voiceLocale"]=="ru-RU"{1}else{0},
            voice_note:"Удерживай кнопку для команды.".into(),voice_held:false,voice:None,tray:None,tray_failed:false,hidden:false,tray_exit:false,
            startup_hidden:!smoke&&std::env::args().any(|a|a==crate::lifecycle::START_HIDDEN_ARG),last_restore:Instant::now(),last_profile_tick:Instant::now()-Duration::from_secs(1)}
    }
}
impl App {
    pub(super) fn selected_stable_id(&self)->Option<String>{
        let id=self.physical_selected()?;
        self.physical_devices().iter().find(|d|d["id"]==id&&d["stable"]==true).map(|_|id.to_owned())
    }
    pub(super) fn selected_virtual_usb(&self)->bool{
        if let Some(id)=self.physical_selected(){if let Some(d)=self.physical_devices().iter().find(|d|d["id"]==id){return d["virtual_usb"]==true;}}
        self.status["virtualUsb"]==true
    }
    pub(super) fn hidden_for_render(&self)->bool{self.rt.hidden}
    pub(super) fn rebuild_tray_language(&mut self){
        // Language can only be changed with the Settings window visible.
        if !self.rt.hidden {self.rt.tray=None;self.rt.tray_failed=false;}
    }
    pub(super) fn profile_select_editor(&mut self,id:String){
        if let Some(p)=self.rt.profiles.store.get(&id){
            self.rt.profiles.name=display_profile_name(&p.id,&p.name);self.rt.profiles.manual_fx=p.settings["manualFx"]==true;
            self.rt.profiles.selected=id;self.rt.profiles.game_offset=0;self.rt.profiles.delete_armed=false;
        }
    }
    pub(super) fn profile_edit<T>(&mut self,f:impl FnOnce(&mut ProfileStore)->Result<T,String>)->Option<T>{
        if self.smoke||!self.rt.profiles.writable{return None;}
        let old=self.rt.profiles.store.clone();
        match f(&mut self.rt.profiles.store).and_then(|result|self.rt.profiles.store.save(&dir()).map(|_|result)){
            Ok(result)=>{
                let paths=self.rt.profiles.store.game_paths();
                if let Some(w)=self.rt.profiles.watcher.as_mut(){w.set_paths(paths);}
                Some(result)
            }
            Err(e)=>{self.rt.profiles.store=old;self.note(e);None}
        }
    }
    pub(super) fn sync_active_profile(&mut self) {
        if self.smoke||!self.rt.profiles.writable{return;}
        let id=self.rt.profiles.active.clone();
        let Some(existing)=self.rt.profiles.store.get(&id).map(|p|p.settings.clone())else{return;};
        let owns_fx=existing["manualFx"]==true;
        let mut value=self.profile_snapshot(existing);
        value["manualFx"]=json!(owns_fx);
        self.profile_edit(|s|s.update(&id,value));
    }
    pub(super) fn profile_snapshot(&self,mut existing:Value)->Value{
        if !existing.is_object(){existing=json!({});}
        existing["fx"]=json!(self.fx);existing["dead"]=json!(self.dead);
        existing["rgb"]=json!(self.color);existing["playerMask"]=json!(self.player_mask);
        existing["lighting"]=self.lighting.json();existing["lightingDraft"]=self.draft_lighting().json();
        existing["feedback"]=self.adv.feedback_applied.json();
        existing["manualFx"]=json!(self.rt.profiles.manual_fx);
        existing["audioHaptics"]=self.adv.haptic.command("audio-config");
        existing
    }
    pub(super) fn profile_activate(&mut self,id:&str){
        if self.smoke||self.adv.running()||self.operation_busy(){return;}
        let id=id.to_owned();
        let device=self.selected_stable_id();
        if self.profile_edit(|s|s.select_manual(&id,device.as_deref())).is_some(){
            self.rt.profiles.selector.manual_override(device.as_deref(),&self.rt.profiles.running);
            self.rt.profiles.source="Вручную".into();
            self.apply_profile(&id,true);
        }
    }
    fn guarded_profile_ready(&self)->bool {
        self.physical_selected().is_some_and(|id|self.frame["device_id"]==id)&&self.frame["online"]==true&&self.frame["writable"]==true&&!self.operation_busy()&&!self.adv.running()&&!self.selected_virtual_usb()
    }
    fn apply_profile(&mut self,id:&str,persist:bool){
        let Some(p)=self.rt.profiles.store.get(id).cloned() else{return;};
        let previous_light=self.lighting;let previous_feedback=self.adv.feedback_applied;
        if let Ok(fx)=serde_json::from_value::<Pair>(p.settings["fx"].clone()){
            self.fx=fx.map(|mut f|{f[0]=f[0].min(3);f[1]=if f[0]==2{f[1].clamp(2,7)}else{f[1].min(9)};f[2]=f[2].clamp(1,8);f[3]=f[3].clamp(1,80);f});self.custom=self.fx;
        }
        self.preset=0;
        self.dead=p.settings["dead"].as_u64().unwrap_or(10).min(45) as u8;
        let(color,mask,light)=draft_lights(&p.settings);
        self.color=color;self.player_mask=mask;self.lighting=light;
        self.adv.light_draft=if p.settings["lightingDraft"].is_object(){Lighting::from_json(&p.settings["lightingDraft"])}else if light.manual(){light}else{Lighting{rgb:Some(color),players:Some(mask),..light}};
        let feedback=Feedback::from_json(&p.settings["feedback"]);
        self.adv.feedback=feedback;self.adv.feedback_applied=feedback;
        // Profile changes never start audio capture, switch transport, or enable speech.
        let source=self.adv.haptic.source.clone();let target=self.adv.haptic.target.clone();
        self.adv.haptic=HapticSettings::from_json(&p.settings["audioHaptics"]);
        self.adv.haptic.source=source;self.adv.haptic.target=target;
        self.rt.profiles.active=id.to_owned();
        self.rt.profiles.pending=!self.guarded_profile_ready();
        if self.guarded_profile_ready(){
            self.send(json!({"op":"dead","dead":self.dead}));
            if self.lighting.manual()||previous_light.manual(){self.send(json!({"op":"lighting-restore","lighting":self.lighting.json()}));}
            if feedback!=Feedback::default()||previous_feedback!=Feedback::default(){self.send(json!({"op":"feedback-restore","feedback":feedback.json()}));}
            if p.settings["manualFx"]==true{self.send(json!({"op":"fx","left":self.fx[0],"right":self.fx[1]}));}
            else if self.frame["manual"]==true{self.send(json!({"op":"reset"}));}
        }
        if persist&&self.selected_stable_id().is_none(){if let Err(e)=self.persist_profile(){self.note(e);return;}}
        let display=display_profile_name(&p.id,&p.name);
        self.note(if self.rt.profiles.pending{format!("Профиль {}: эффекты ждут прямой HID",display)}else{format!("Профиль: {}",display)});
    }
    fn profile_tick(&mut self){
        if let Some(result)=self.rt.profiles.watcher.as_ref().and_then(GameWatcher::poll){
            match result{Ok(set)=>{self.rt.profiles.running=set;self.rt.profiles.issue.clear();},Err(e)=>{self.rt.profiles.issue=e;}}
        }
        if self.operation_busy()||self.adv.running(){return;}
        let device=self.selected_stable_id();
        let choice=self.rt.profiles.selector.choose(&self.rt.profiles.store,device.as_deref(),&self.rt.profiles.running);
        let identity=self.physical_selected().map(str::to_owned);
        let changed_device=identity!=self.rt.profiles.last_device;
        let has_device=identity.is_some();
        self.rt.profiles.last_device=identity;
        self.rt.profiles.source=match &choice.source{SelectionSource::Manual=>"Вручную".into(),SelectionSource::Device=>"Для контроллера".into(),SelectionSource::Game(path)=>format!("Игра: {}",path.rsplit(['\\','/']).next().unwrap_or(path))};
        if choice.id!=self.rt.profiles.active||(changed_device&&has_device)||(self.rt.profiles.pending&&self.guarded_profile_ready()){
            self.apply_profile(&choice.id,false);
        }
    }
    pub(super) fn apply_lifecycle(&mut self){
        if self.smoke{return;}
        let mut draft=self.rt.prefs_draft.clone();
        draft.idle_minutes=self.rt.idle_enabled.then_some(self.rt.idle_draft.clamp(1,120) as u32);
        if let Err(e)=draft.save(&dir()){self.note(e);return;}
        let old=self.rt.prefs.clone();self.rt.prefs=draft.clone();self.rt.prefs_draft=draft;
        self.rt.tray_failed=false;
        if self.rt.prefs.idle_minutes!=old.idle_minutes{self.send(json!({"op":"idle-config","minutes":self.rt.prefs.idle_minutes}));}
        if self.rt.prefs.start_hidden!=old.start_hidden&&matches!(self.rt.autorun,Some(AutorunStatus::Enabled{..})){
            self.set_autorun(true);
        }else{self.note("Настройки сохранены");}
    }
    pub(super) fn set_autorun(&mut self,enabled:bool){
        if self.smoke{return;}
        let result=std::env::current_exe().map_err(|e|e.to_string()).and_then(|p|{
            crate::lifecycle::set_autorun(&p,enabled,self.rt.prefs.start_hidden)?;
            crate::lifecycle::autorun_status(&p)
        });
        match result{Ok(s)=>{self.rt.autorun=Some(s);self.note("Настройка автозапуска обновлена");},Err(e)=>self.note(e)}
    }
    fn hide_to_tray(&mut self,ctx:&Context)->bool{
        if self.smoke&&!self.tray_smoke{return false;}
        if self.rt.tray.as_ref().is_some_and(|t|t.hide()){
            self.rt.hidden=true;
            ctx.send_viewport_cmd(ViewportCommand::Visible(false));true
        }else{self.note("Трей недоступен — окно не скрыто");false}
    }
    pub(super) fn request_close(&mut self,ctx:&Context){
        if !self.rt.tray_exit&&self.rt.prefs.close_to_tray&&self.hide_to_tray(ctx){return;}
        self.rt.tray_exit=true;ctx.send_viewport_cmd(ViewportCommand::Close)
    }
    pub(super) fn runtime_tick(&mut self,ctx:&Context,frame:&eframe::Frame){
        if self.smoke&&!self.tray_smoke{return;}
        let current=self.physical_selected().map(str::to_owned);
        if current!=self.rt.profiles.last_device||self.rt.profiles.pending&&self.guarded_profile_ready()||self.rt.last_profile_tick.elapsed()>=Duration::from_millis(250){
            self.rt.last_profile_tick=Instant::now();
            self.profile_tick();
        }
        let need_tray=self.rt.prefs.minimize_to_tray||self.rt.prefs.close_to_tray||self.rt.startup_hidden;
        if need_tray&&self.rt.tray.is_none()&&!self.rt.tray_failed{
            match Tray::new_localized(frame,ctx,i18n::tr("Открыть KuroSense").as_ref(),i18n::tr("Выход").as_ref()){Ok(t)=>self.rt.tray=Some(t),Err(e)=>{self.rt.tray_failed=true;self.note(e);}}
        }
        if self.rt.startup_hidden && self.rt.tray.as_ref().is_some_and(Tray::is_ready){
            self.rt.startup_hidden=false;self.hide_to_tray(ctx);
        }
        let event=self.rt.tray.as_ref().and_then(Tray::poll);
        match event{
            Some(TrayEvent::Restore)=>{self.rt.hidden=false;self.rt.last_restore=Instant::now();
                ctx.send_viewport_cmd(ViewportCommand::Visible(true));ctx.send_viewport_cmd(ViewportCommand::Minimized(false));ctx.send_viewport_cmd(ViewportCommand::Focus);}
            Some(TrayEvent::Exit)=>{self.rt.tray_exit=true;ctx.send_viewport_cmd(ViewportCommand::Close);}
            None=>{}
        }
        if !self.rt.hidden&&self.rt.prefs.minimize_to_tray&&self.rt.last_restore.elapsed()>Duration::from_secs(1)&&ctx.input(|i|i.viewport().minimized==Some(true)){self.hide_to_tray(ctx);}
        if !self.rt.tray_exit&&self.rt.prefs.close_to_tray&&ctx.input(|i|i.viewport().close_requested())&&self.hide_to_tray(ctx){
            ctx.send_viewport_cmd(ViewportCommand::CancelClose);
        }
        if self.rt.voice_held&&!ctx.input(|i|i.pointer.primary_down()){
            self.rt.voice_held=false;if let Some(v)=self.rt.voice.as_mut(){v.release();self.rt.voice_note="Распознаю…".into();}
        }
        if self.rt.voice_held&&self.rt.voice.as_ref().is_some_and(VoiceSession::is_listening){self.rt.voice_note="Слушаю… отпусти после команды.".into();}
        let action=self.rt.voice.as_mut().and_then(VoiceSession::poll);
        if let Some(action)=action{
            self.rt.voice=None;self.rt.voice_held=false;
            match action{
                Ok(Some(a))=>{self.rt.voice_note="Команда распознана.".into();self.voice_action(a);}
                Ok(None)=>self.rt.voice_note="Команда не распознана.".into(),
                Err(e)=>self.rt.voice_note=e,
            }
        }
    }
    pub(super) fn voice_press(&mut self){
        if self.smoke||self.rt.voice.is_some()||!self.rt.voice_opt_in{return;}
                let all=self.rt.profiles.store.profiles();
        let alias=self.rt.voice_locale==0&&!all.iter().any(|p|p.id!="default"&&p.name.eq_ignore_ascii_case("Default"));
        let names=all.iter().map(|p|if alias&&p.id=="default"&&p.name=="По умолчанию"{"Default".into()}else{p.name.clone()}).collect::<Vec<_>>();
        match VoiceSession::begin(true,if self.rt.voice_locale==1{"ru-RU"}else{"en-US"},&names){
            Ok(v)=>{self.rt.voice=Some(v);self.rt.voice_held=true;self.rt.voice_note="Подготовка локального распознавания…".into();}
            Err(e)=>self.rt.voice_note=e
        }
    }
    fn voice_action(&mut self,action:VoiceAction){
        let ready=self.physical_selected().is_some_and(|id|self.frame["device_id"]==id)&&self.frame["online"]==true&&self.frame["writable"]==true&&!self.operation_busy()&&!self.adv.running()&&!self.selected_virtual_usb();
        match action{
            VoiceAction::Profile(name)=>{
                                let id=self.rt.profiles.store.profiles().iter().find(|p|p.name.to_lowercase()==name.to_lowercase()).map(|p|p.id.clone())
                    .or_else(||(self.rt.voice_locale==0&&name.eq_ignore_ascii_case("Default")&&self.rt.profiles.store.get("default").is_some_and(|p|p.name=="По умолчанию")).then_some("default".into()));
                if let Some(id)=id{self.profile_activate(&id)}else{self.note("Профиль не найден")}
            }
            VoiceAction::Light(on) if ready=>{
                let old=self.lighting;
                // Voice controls only RGB. A spoken "off" explicitly selects black,
                // not game ownership; the retained picker colour is restored by "on".
                self.lighting.rgb=Some(if on&&self.color==[0;3]{DEFAULT_COLOR}else if on{self.color}else{[0;3]});
                self.lighting.rgb_mode=0;
                if let Err(e)=self.persist_profile(){self.lighting=old;self.note(e);}
                else{self.sync_active_profile();self.send(json!({"op":"lighting-restore","lighting":self.lighting.json()}));}
            }
            VoiceAction::Haptics(on) if ready=>{
                let f=Feedback{rumble_gain:if on{self.adv.feedback.rumble_gain.max(1)}else{0},..self.adv.feedback_applied};
                self.apply_feedback(f);
            }
            VoiceAction::TriggerMode(mode) if ready=>{
                if mode=="off"{self.send(json!({"op":"reset"}))}
                else if mode=="resistance"||mode=="pulse"{
                    for f in &mut self.fx{f[0]=if mode=="pulse"{3}else{1};f[1]=f[1].min(9);f[2]=f[2].clamp(1,8);f[3]=f[3].clamp(1,80);}
                    self.send(json!({"op":"fx","left":self.fx[0],"right":self.fx[1]}));
                }
            }
            _=>self.note("Команда ждёт прямое свободное подключение HID.")
        }
    }
}
