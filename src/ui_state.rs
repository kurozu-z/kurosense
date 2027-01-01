
use super::*;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Lighting {
    pub rgb: Option<[u8; 3]>,
    pub players: Option<u8>,
    pub rgb_mode: u8,
    pub rgb_end: [u8;3],
    pub period_ms: u16,
    pub player_mode: u8,
}
impl Default for Lighting {
    fn default() -> Self { Self {rgb:None,players:None,rgb_mode:0,rgb_end:[86,160,255],period_ms:5000,player_mode:0} }
}
impl Lighting {
    pub fn from_json(v: &Value) -> Self {
        let d=Self::default();
        Self {
            rgb:serde_json::from_value(v["rgb"].clone()).ok(),
            players:v["players"].as_u64().filter(|n|*n<=31).map(|n|n as u8),
            rgb_mode:match v["rgbMode"].as_str(){Some("cycle")=>1,Some("battery")=>2,_=>0},
            rgb_end:serde_json::from_value(v["rgbEnd"].clone()).unwrap_or(d.rgb_end),
            period_ms:v["periodMs"].as_u64().unwrap_or(d.period_ms as u64).clamp(1500,30000) as u16,
            player_mode:if v["playerMode"]=="battery"{1}else{0},
        }
    }
    pub fn json(self) -> Value {
        json!({"rgb":self.rgb,"players":self.players,"rgbMode":(["solid","cycle","battery"][self.rgb_mode.min(2) as usize]),
            "rgbEnd":self.rgb_end,"periodMs":self.period_ms,"playerMode":if self.player_mode==1{"battery"}else{"mask"}})
    }
    pub fn manual(self)->bool {self.rgb.is_some()||self.players.is_some()}
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Feedback {
    pub mute_led: Option<u8>,
    pub speaker: Option<u8>,
    pub headset: Option<u8>,
    pub rumble_gain:u8,
    pub hd_gain:u8,
    pub touch_strength:Option<u8>,
}
impl Default for Feedback {
    fn default()->Self {Self {mute_led:None,speaker:None,headset:None,rumble_gain:100,hd_gain:100,touch_strength:None}}
}
impl Feedback {
    pub fn from_json(v:&Value)->Self {
        let opt=|k:&str,max:u64|v[k].as_u64().filter(|x|*x<=max).map(|x|x as u8);
        Self{mute_led:opt("muteLed",2),speaker:opt("speaker",100),headset:opt("headset",100),
            rumble_gain:opt("rumbleGain",100).unwrap_or(100),hd_gain:opt("hdGain",100).unwrap_or(100),touch_strength:opt("touchStrength",100)}
    }
    pub fn json(self)->Value {json!({"muteLed":self.mute_led,"speaker":self.speaker,"headset":self.headset,
        "rumbleGain":self.rumble_gain,"hdGain":self.hd_gain,"touchStrength":self.touch_strength})}
}
#[derive(Clone)]
pub(super) struct HapticSettings {
    pub mode:String,
    pub source:String,
    pub target:String,
    pub gain:u8,
    pub eq:[i8;3],
    pub delay:u8,
    pub adaptive:bool,
}
impl Default for HapticSettings {
    fn default()->Self{Self{mode:"hd".into(),source:String::new(),target:String::new(),gain:50,eq:[0;3],delay:0,adaptive:false}}
}
impl HapticSettings {
    pub fn from_json(v:&Value)->Self {
        let d=Self::default();
        Self{mode:if v["mode"]=="rumble"{"rumble".into()}else{"hd".into()},source:v["source"].as_str().unwrap_or("").into(),target:v["target"].as_str().unwrap_or("").into(),
            gain:v["gain"].as_u64().unwrap_or(d.gain as u64).min(100) as u8,
            eq:std::array::from_fn(|i|v["eq"][i].as_i64().unwrap_or(0).clamp(-12,12) as i8),
            delay:v["delay_ms"].as_u64().unwrap_or(0).min(120) as u8,adaptive:v["adaptive"]==true}
    }
    pub fn command(&self,op:&str)->Value {json!({"op":op,"mode":self.mode,"source":self.source,"target":self.target,
        "gain":self.gain,"eq":self.eq,"delay_ms":self.delay,"adaptive":self.adaptive})}
    pub fn valid(&self,status:&Value)->bool {
        if self.source.is_empty(){return false;}
        let exists=|key:&str,id:&str|status[key].as_array().is_some_and(|a|a.iter().any(|x|x["id"]==id));
        exists("sources",&self.source)&&(self.mode=="rumble"||(!self.target.is_empty()&&self.source!=self.target&&exists("targets",&self.target)))
    }
}
#[derive(Default)]
pub(super) struct Advanced {
    pub light_draft:Lighting,
    pub feedback:Feedback,
    pub feedback_applied:Feedback,
    pub haptic:HapticSettings,
    pub audio_status:Value,
    pub audio_pending:bool,
    pub audio_tab:usize,
    pub device_roster:Value,
    pub diag_tab:usize,
}
impl Advanced {
    pub fn load(prefs:&Value,color:[u8;3],players:u8,lighting:Lighting)->Self{
        let draft=if prefs["lightingDraft"].is_object(){Lighting::from_json(&prefs["lightingDraft"])}else if lighting.manual(){lighting}else{Lighting{rgb:Some(color),players:Some(players),..lighting}};
        let applied=Feedback::from_json(&prefs["feedback"]);
        Self{light_draft:draft,feedback:applied,feedback_applied:applied,haptic:HapticSettings::from_json(&prefs["audioHaptics"]),..Default::default()}
    }
    pub fn running(&self)->bool{self.audio_status["running"]==true}
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn advanced_preferences_keep_opt_in_and_clamp_ranges(){
        let l=Lighting::from_json(&json!({"rgb":[1,2,3],"players":17,"rgbMode":"cycle","rgbEnd":[4,5,6],"periodMs":50000,"playerMode":"battery"}));
        assert_eq!(l.period_ms,30000);
        assert_eq!(Lighting::from_json(&l.json()),l);
        assert!(!Lighting::default().manual());
        let f=Feedback::from_json(&json!({"muteLed":3,"speaker":101,"touchStrength":0,"rumbleGain":0}));
        assert_eq!(f.mute_led,None);assert_eq!(f.speaker,None);assert_eq!(f.touch_strength,Some(0));assert_eq!(f.rumble_gain,0);
        let mut h=HapticSettings::default();
        let s=json!({"sources":[{"id":"s","name":"Speakers"}],"targets":[{"id":"t","name":"Quad DualSense"}]});
        assert!(!h.valid(&s));h.source="s".into();h.target="t".into();assert!(h.valid(&s));h.target="s".into();assert!(!h.valid(&s));
    }
}


// Rendering cadence is independent of HID polling and emulation. Only the visible
// UI changes pace; raw reports, output timing and the worker's state stay intact.
#[derive(Clone,Debug,PartialEq,Eq)]
struct VisibleControls {
    axes:[i16;4],
    triggers:[i16;2],
    keys:[u8;3],
    touches:[Option<(u8,u16,u16)>;2],
}
impl VisibleControls {
    fn from_frame(frame:&Value)->Self{
        let s=&frame["state"];
        let touches=std::array::from_fn(|i|{
            let slot=&s["touches"][i];
            Some((slot["id"].as_u64()? as u8,slot["x"].as_u64()? as u16,slot["y"].as_u64()? as u16))
        });
        Self{
            axes:std::array::from_fn(|i|s["axes"][i].as_i64().unwrap_or(128).clamp(0,255) as i16),
            triggers:[s["lt"].as_i64().unwrap_or(0).clamp(0,255) as i16,s["rt"].as_i64().unwrap_or(0).clamp(0,255) as i16],
            keys:std::array::from_fn(|i|s["keys"][i].as_u64().unwrap_or(if i==0{8}else{0}) as u8),touches,
        }
    }
    fn visibly_changed(&self,other:&Self)->bool{
        self.keys!=other.keys||self.touches!=other.touches||
            self.axes.iter().zip(other.axes).any(|(a,b)|(*a-b).abs()>=3)||
            self.triggers.iter().zip(other.triggers).any(|(a,b)|(*a-b).abs()>=2)
    }
}
pub(super) struct UiCadence{
    controls:Option<VisibleControls>,
    orientation:Option<[f64;4]>,
    controls_until:Instant,
    motion_until:Instant,
    online:bool,
}
impl Default for UiCadence{
    fn default()->Self{
        let now=Instant::now();
        Self{controls:None,orientation:None,controls_until:now,motion_until:now,online:false}
    }
}
impl UiCadence{
    fn orientation(frame:&Value)->Option<[f64;4]>{
        let p=frame["pose"].as_array()?;
        if p.len()!=4{return None;}
        let q=[p[0].as_f64()?,p[1].as_f64()?,p[2].as_f64()?,p[3].as_f64()?];
        q.iter().all(|x|x.is_finite()).then_some(q)
    }
    fn orientation_changed(a:[f64;4],b:[f64;4])->bool{
        // q and -q represent the same rotation. Keep an anchor so gradual motion
        // accumulates rather than disappearing into a per-frame noise threshold.
        let same=a.iter().zip(b).map(|(x,y)|(x-y)*(x-y)).sum::<f64>();
        let opposite=a.iter().zip(b).map(|(x,y)|(x+y)*(x+y)).sum::<f64>();
        same.min(opposite)>0.000001
    }
    pub(super) fn observe(&mut self,frame:&Value,now:Instant){
        if frame["online"]!=true{
            self.controls=None;self.orientation=None;self.online=false;return;
        }
        if !self.online{
            self.online=true;self.controls_until=now+Duration::from_millis(400);
            self.motion_until=now+Duration::from_millis(400);
        }
        let current=VisibleControls::from_frame(frame);
        if self.controls.as_ref().is_none_or(|a|a.visibly_changed(&current)){
            self.controls_until=now+Duration::from_millis(380);
            self.controls=Some(current);
        }
        if let Some(q)=Self::orientation(frame){
            if self.orientation.is_none_or(|a|Self::orientation_changed(a,q)){
                self.orientation=Some(q);self.motion_until=now+Duration::from_millis(350);
            }
        }
        // Significant measured angular velocity keeps the viewport at full cadence
        // even when a tiny incremental rotation has not yet crossed the anchor.
        if frame["motion_readout"]["gyro"].as_array().is_some_and(|g|g.iter().any(|n|n.as_f64().is_some_and(|n|n.abs()>=0.6))){
            self.motion_until=now+Duration::from_millis(350);
        }
    }
    pub(super) fn delay(&self,page:usize,diag_tab:usize,voice:bool,busy:bool,streaming:bool,now:Instant)->Duration{
        let milliseconds=if voice{40}
            else if page==4&&self.online&&now<self.motion_until{16}
            else if page==0&&self.online&&now<self.controls_until{32}
            else if page==3&&diag_tab==0&&self.online&&now<self.controls_until{32}
            else if busy{65}
            else if page==0&&self.online{64}
            else if page==4&&self.online{64}
            else if page==3&&diag_tab==0&&self.online{100}
            else if page==5&&streaming{125}
            else{180};
        Duration::from_millis(milliseconds)
    }
}
#[cfg(test)]
mod cadence_tests{
    use super::*;
    fn frame(axes:[u8;4],pose:[f64;4],gyro:f64)->Value{
        json!({"online":true,"state":{"axes":axes,"keys":[8,0,0],"lt":0,"rt":0,"touches":[null,null]},
             "pose":pose,"motion_readout":{"gyro":[gyro,0.,0.]}})
    }
    #[test]
    fn idle_jitter_keeps_home_quiet_and_real_change_wakes_it(){
        let mut c=UiCadence::default();let now=Instant::now();
        c.observe(&frame([128;4],[1.,0.,0.,0.],0.),now);
        let idle=now+Duration::from_secs(1);
        c.observe(&frame([127,129,128,127],[1.,0.,0.,0.],0.),idle);
        assert_eq!(c.delay(0,0,false,false,false,idle),Duration::from_millis(64));
        c.observe(&frame([170,129,128,127],[1.,0.,0.,0.],0.),idle);
        assert_eq!(c.delay(0,0,false,false,false,idle),Duration::from_millis(32));
    }
    #[test]
    fn active_orientation_retains_sixteen_ms_and_static_pages_do_not(){
        let mut c=UiCadence::default();let now=Instant::now();
        c.observe(&frame([128;4],[1.,0.,0.,0.],0.),now);
        let idle=now+Duration::from_secs(1);
        c.observe(&frame([128;4],[-1.,0.,0.,0.],0.),idle);
        assert_eq!(c.delay(4,0,false,false,false,idle),Duration::from_millis(64));
        c.observe(&frame([128;4],[0.995,0.0998,0.,0.],5.),idle);
        assert_eq!(c.delay(4,0,false,false,false,idle),Duration::from_millis(16));
        assert_eq!(c.delay(8,0,false,false,false,idle),Duration::from_millis(180));
        assert_eq!(c.delay(8,0,true,false,false,idle),Duration::from_millis(40));
    }
}
