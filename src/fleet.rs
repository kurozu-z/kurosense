//! A supervisor routes UI commands to one physical controller, never to "the first
//! HID handle". Each controller polls independently, including unselected players.
use super::*;
use crate::io::Endpoint;
use std::collections::{BTreeMap,HashMap,HashSet};

const GRACE:Duration=Duration::from_secs(5);
const LIVE_FORWARD:Duration=Duration::from_millis(6);
// With no device lanes there are no inbound HID messages to forward. Wake for
// the next scheduled scan/status or an actual UI command, not empty polling.
fn supervisor_wait(now:Instant, has_lanes:bool,running:bool,next_scan:Instant,next_audio:Instant)->Duration {
    if has_lanes{return LIVE_FORWARD;}
    let deadline=if running {next_scan.min(next_audio)}else{next_audio};
    deadline.saturating_duration_since(now).min(Duration::from_millis(250))
}
struct Lane {
    ep:Endpoint, tx:mpsc::Sender<Value>, reply:mpsc::Receiver<Value>,
    thread:Option<thread::JoinHandle<()>>, absent:Option<Instant>,
}
impl Lane {
    fn spawn(ep:Endpoint)->Self {
        let (tx,rx)=mpsc::channel(); let (out,reply)=mpsc::channel(); let desc=ep.clone();
        let handle=thread::spawn(move|| super::device_worker(rx,Proxy(out),desc));
        Self {ep,tx,reply,thread:Some(handle),absent:None}
    }
    fn shutdown(&mut self) { let _=self.tx.send(json!({"op":"exit"})); }
    fn finish(&mut self) { if let Some(t)=self.thread.take(){let _=t.join();} }
}
fn reserved(e:&Endpoint,forwarded:usize,owners:Option<&[String]>)->bool{
    if e.virtual_usb{return true;}
    if forwarded==0{return false;}
    // An incomplete/ACL-denied vDS ownership list cannot establish which BT input is free.
    let Some(owners)=owners.filter(|v|v.len()>=forwarded) else {return e.bt;};
    crate::io::physical_mac(&e.id).map_or(e.bt,|mac|owners.iter().any(|v|v.eq_ignore_ascii_case(mac)))
}
fn select_paths(found:&[Endpoint],prefer_virtual:bool,owners:Option<&[String]>)->BTreeMap<String,Endpoint>{
    let mut routed=BTreeMap::<String,Endpoint>::new();
    let forwarded=found.iter().filter(|e|e.virtual_usb).count();
    for e in found {
        if !e.virtual_usb && (reserved(e,forwarded,owners) || (prefer_virtual && forwarded==0 && e.bt)){continue;}
        let rank=|x:&Endpoint|(x.virtual_usb,x.bt);
        if routed.get(&e.id).is_none_or(|old|(rank(e),&e.path)<(rank(old),&old.path)) {routed.insert(e.id.clone(),e.clone());}
    }
    routed
}
// Only declarative preferences are safe to replay. Never defer buzz, emulation,
 // capture, idle disconnect or any one-shot action. The legacy unscoped settings may
 // migrate to one controller only, never silently to two or to a later substitution.
#[derive(Default)]
struct Pending {
    initial:BTreeMap<String,Value>,
    scoped: BTreeMap<String,BTreeMap<String,Value>>,
    scope_seen:bool,
}
impl Pending {
    fn save(&mut self,scope:&str,v:Value){
        let op=v["op"].as_str().unwrap_or_default().to_owned();
        if !matches!(op.as_str(),"lighting-restore"|"feedback-restore"|"dead"){return;}
        if scope.is_empty() && !self.scope_seen {self.initial.insert(op,v);}
        else if crate::io::physical_mac(scope).is_some() && (self.scoped.contains_key(scope)||self.scoped.len()<16){
            self.scoped.entry(scope.into()).or_default().insert(op,v);
        }
    }
    fn take(&mut self,id:&str,migrate:bool)->Vec<Value>{
        let mut data=BTreeMap::new();
        if migrate && !self.scope_seen {self.scope_seen=true;data=std::mem::take(&mut self.initial);}
        if let Some(s)=self.scoped.remove(id){data.extend(s);}
        data.into_values().collect()
    }
}
fn stop(lanes:&mut BTreeMap<String,Lane>){
    for a in lanes.values_mut(){a.shutdown()}
    for a in lanes.values_mut(){a.finish()}
    lanes.clear();
}
pub(super) fn worker(rx:mpsc::Receiver<Value>,p:Proxy) {
    let mut cache=HashMap::<String,Endpoint>::new();
    let mut lanes=BTreeMap::<String,Lane>::new();
    let mut pending=Pending::default();let mut chosen=false;
    let mut selected=String::new(); let mut last_roster=Value::Null;let mut roster_dirty=true;
    let mut next=Instant::now();
    let mut owner_cache=None::<Vec<String>>;let mut owner_check=next;
    let mut running=true;let mut prefer_usb=false;
    let mut last_no_device=None::<Instant>;
    let mut ah=audio::haptics::Engine::default(); let mut next_audio=Instant::now(); let mut last_audio=Value::Null;
    let mut selected_online=false; let mut selected_writable=false; let mut rumble_owner=String::new(); let mut next_rumble=Instant::now(); let mut idle_config=Value::Null;
    loop {
        let now=Instant::now();
        if running && now>=next {
            next=now+Duration::from_millis(if lanes.is_empty(){1000}else{550});
            let paths=io::pads();
            let live:HashSet<&str>=paths.iter().map(|(s,_)|s.as_str()).collect();
            cache.retain(|k,_|live.contains(k.as_str()));
            for (path,bt) in paths {
                if !cache.contains_key(&path) { if let Some(e)=Endpoint::discover(path.clone(),bt){cache.insert(path,e);} }
            }
            let found=cache.values().cloned().collect::<Vec<_>>();
            let forwarded=found.iter().filter(|e|e.virtual_usb).count();
            if forwarded==0 {owner_cache=None;owner_check=now;}
            else if now>=owner_check { owner_cache=crate::bridge::registered_addresses();owner_check=now+Duration::from_secs(2); }
            let routed=select_paths(&found,prefer_usb,owner_cache.as_deref());
            for (id,ep) in &routed {
                if let Some(l)=lanes.get_mut(id) {
                    if l.absent.take().is_some() || l.ep.path!=ep.path {
                        roster_dirty=true;
                        if *id==selected {ah.stop();selected_online=false;selected_writable=false;}
                        let _=l.tx.send(json!({"op":"__endpoint","path":ep.path,"bt":ep.bt}));
                        l.ep=ep.clone();
                    }
                } else if lanes.len()<16 {
                    roster_dirty=true;
                    let lane=Lane::spawn(ep.clone());let _=lane.tx.send(json!({"op":"idle-config","minutes":idle_config}));lanes.insert(id.clone(),lane);
                }
            }
            for (id,l) in &mut lanes {
                if !routed.contains_key(id) && l.absent.is_none(){
                    roster_dirty=true;
                    if *id==selected {ah.stop();selected_online=false;selected_writable=false;}
                    l.absent=Some(now);
                    let _=l.tx.send(json!({"op":"__absent"}));
                }
                if forwarded!=0 && (reserved(&l.ep,forwarded,owner_cache.as_deref()) || owner_cache.as_ref().is_none_or(|o|o.len()<forwarded)) { let _=l.tx.send(json!({"op":"__vds-lock"})); }
            }
            lanes.retain(|_,l|{
                let keep=!l.absent.is_some_and(|t| !l.ep.stable||now.duration_since(t)>=GRACE);
                if !keep{l.shutdown();l.finish();}keep
            });
            // Retain the selected controller across a brief USB/BT switchover.
            if !lanes.contains_key(&selected){
                roster_dirty |= !selected.is_empty() || !lanes.is_empty();
                selected_online=false;selected_writable=false;
                ah.stop();
                selected=lanes.values().find(|l|l.absent.is_none())
                    .map(|l|l.ep.id.clone()).unwrap_or_default();
            }
            if lanes.is_empty() && last_no_device.is_none_or(|t|t.elapsed()>=Duration::from_secs(2)){
                last_no_device=Some(now);
                let _=p.send_event(json!({"online":false,"xb":false,"emulation":"none","error":"No accessible DualSense. Connect a controller or check its HID permissions."}));
            } else if !lanes.is_empty(){last_no_device=None;}
        }
        let wait=supervisor_wait(Instant::now(),!lanes.is_empty(),running,next,next_audio);
        let cmd=match rx.recv_timeout(wait){
            Ok(v)=>Some(v),Err(mpsc::RecvTimeoutError::Timeout)=>None,
            Err(mpsc::RecvTimeoutError::Disconnected)=>{ah.stop();stop(&mut lanes);return}
        };
        if let Some(v)=cmd {
            // KS_FLEET_COMMAND: gate capture on selected_online && present physical endpoint.
            let op=v["op"].as_str().unwrap_or("");
            match op {
                "exit"=>{ah.stop();stop(&mut lanes);return;}
                "pause"|"rescan"=>{
                    selected_online=false;selected_writable=false;
                    ah.stop();
                    stop(&mut lanes); cache.clear(); roster_dirty=true;
                    running=op=="rescan";prefer_usb=v["usb"]==true;next=Instant::now();
                    let _=p.send_event(json!({"online":false,"xb":false,"emulation":"none","paused":!running,"error":if running{"Scanning for controllers"}else{"HID monitoring paused"}}));
                }
                "select-device"=>{
                    if let Some(id)=v["id"].as_str().filter(|id|lanes.get(*id).is_some_and(|l|l.absent.is_none())){
                        chosen=true;
                        if selected!=id{
                            roster_dirty=true;
                            selected_online=false;selected_writable=false;
                            ah.stop();
                            selected=id.into();
                            let _=p.send_event(json!({"online":false,"xb":false,"emulation":"none","error":"Switching controller","device_id":selected}));
                        }
                    }
                }
                "idle-config"=>{idle_config=v["minutes"].clone();for l in lanes.values(){let _=l.tx.send(json!({"op":"idle-config","minutes":idle_config}));}}
                "audio-list"|"audio-config"|"audio-stop"|"audio-start"|"audio-calibrate"=>{
                    if op=="audio-start" && (!selected_online || !lanes.get(&selected).is_some_and(|l|l.absent.is_none()) || (v["mode"]=="rumble" && (!selected_writable||lanes.get(&selected).is_none_or(|l|l.ep.virtual_usb)))){
                        tell(&p,"Connect and select a compatible writable controller before starting audio haptics.");
                    } else { ah.command(&v); }
                    let st=ah.state();
                    last_audio=st.clone();
                    let _=p.send_event(json!({"audio_haptics":st}));
                }
                // Internal messages are never accepted from public UI input.
                _ if !op.starts_with("__")=>{
                    let id=v["device_id"].as_str().unwrap_or(&selected);
                    let unscoped=v["device_id"].as_str().is_none();
                    let needs_choice=matches!(op,"lighting-restore"|"feedback-restore"|"dead") && unscoped && !pending.scope_seen && !chosen && lanes.values().filter(|l|l.absent.is_none()).count()>1;
                    if matches!(op,"emulation"|"xbox"){
                        let request=v["emulation_request"].as_u64();
                        let id=id.to_owned();
                        if !lanes.get(&id).filter(|l|l.absent.is_none()).is_some_and(|l|l.tx.send(v).is_ok()){
                            let mut r=super::emulation_result(request,None,Some("Selected controller is not accessible".into()));
                            r["device_id"]=json!(id);let _=p.send_event(r);
                        }
                    } else if needs_choice { pending.save("",v); }
                    else if let Some(l)=lanes.get(id).filter(|l|l.absent.is_none()) {
                        let _=l.tx.send(v);
                    } else {let id=id.to_owned();pending.save(&id,v);}

                }
                _=>{}
            }
        }
        if !pending.scope_seen || !pending.scoped.is_empty(){
            let count=lanes.values().filter(|l|l.absent.is_none()).count();
            for (id,l) in lanes.iter().filter(|(_,l)|l.absent.is_none()){
                let migrate=id==&selected && (count==1 || chosen);
                for v in pending.take(id,migrate){let _=l.tx.send(v);}
            }
        }
        let now=Instant::now();
        if now>=next_rumble {
            next_rumble=now+Duration::from_millis(20);
            let motors=ah.rumble(); let target=if motors.is_some()&&selected_online&&selected_writable&&lanes.get(&selected).is_some_and(|l|!l.ep.virtual_usb&&l.absent.is_none()){selected.clone()}else{String::new()};
            if rumble_owner!=target {if let Some(l)=lanes.get(&rumble_owner){let _=l.tx.send(json!({"op":"__audio-rumble","motors":null}));} rumble_owner=target.clone();}
            if let Some(l)=lanes.get(&target){let _=l.tx.send(json!({"op":"__audio-rumble","motors":motors}));}
        }
        if now>=next_audio {
            next_audio=now+Duration::from_millis(250);
            let state=ah.state();
            if state!=last_audio {
                last_audio=state.clone();
                let _=p.send_event(json!({"audio_haptics":state}));
            }
        }
        if roster_dirty {
        roster_dirty=false;
        let roster:Vec<_>=lanes.values().filter(|l|l.absent.is_none()).map(|l|{
            let e=&l.ep;
            let label=if e.edge{"DualSense Edge"}else{"DualSense"};
            let suffix=if e.stable {&e.id[e.id.len()-4..]}else{""};
            json!({"id":e.id,"label":format!("{label} {suffix}").trim_end(),"bt":e.bt,"edge":e.edge,"stable":e.stable,"virtual_usb":e.virtual_usb})
        }).collect();
        let v=json!({"devices":roster,"selected_device":if selected.is_empty(){None}else{Some(selected.as_str())}});
        if last_roster!=v{last_roster=v.clone();let _=p.send_event(v);}
        }
        for (id,l) in &mut lanes {
            for mut v in l.reply.try_iter() {
                // Tagged completion from a former selection must still reach UI so
                // its own watchdog can correlate it. Do not promote its input state.
                if id==&selected || (v["emulation_result"]==true && v["emulation_request"].as_u64().is_some()){
                    if let Some(on)=v["online"].as_bool(){
                        selected_online=on;selected_writable=on&&v["writable"]==true;
                        if !on { ah.stop(); }
                    }
                    v["device_id"]=json!(id);
                    let _=p.send_event(v);
                }
            }
        }
    }
}
#[cfg(test)]
mod tests{
 use super::*;
 fn ep(id:&str,path:&str,bt:bool)->Endpoint{ Endpoint{id:id.into(),path:path.into(),bt,stable:true,edge:false,virtual_usb:false} }
 #[test] fn supervisor_only_polls_when_live_or_deadline_due(){
    let start=Instant::now();let scan=start+Duration::from_millis(550);let audio=start+Duration::from_millis(240);
    assert_eq!(supervisor_wait(start,true,true,scan,audio),Duration::from_millis(6));
    assert_eq!(supervisor_wait(start,false,true,scan,audio),Duration::from_millis(240));
    assert_eq!(supervisor_wait(start,false,false,start,audio),Duration::from_millis(240));
    assert_eq!(supervisor_wait(start,false,true,start,audio),Duration::ZERO);
    assert_eq!(supervisor_wait(start+Duration::from_millis(310),false,true,scan,audio),Duration::ZERO);
    assert_eq!(supervisor_wait(start,false,false,scan,scan),Duration::from_millis(250));
 }
 #[test] fn usb_preferred_only_for_identical_id(){
    let a=ep("a","1",true);let au=ep("a","2",false);let b=ep("b","3",true);
    let map=select_paths(&[a.clone(),b.clone(),au.clone()],false,None);
    assert_eq!(map.len(),2);assert_eq!(map["a"],au);assert_eq!(map["b"],b);
    assert_eq!(select_paths(&[a.clone(),b],false,None)["a"],a);
 }
 #[test] fn offline_replay_only_declarative_and_never_crosses_devices(){
    let (a,b)=("ds5-111111112222","ds5-111111113333");let mut pending=Pending::default();
    pending.save("",json!({"op":"buzz"}));pending.save("",json!({"op":"lighting-restore","v":1}));
    pending.save(a,json!({"op":"lighting-restore","v":2}));pending.save(b,json!({"op":"dead","v":3}));
    assert!(pending.take("else",false).is_empty());
    assert_eq!(pending.take(a,true),vec![json!({"op":"lighting-restore","v":2})]);
    assert_eq!(pending.take(b,true),vec![json!({"op":"dead","v":3})]);
    pending.save("",json!({"op":"feedback-restore"}));assert!(pending.take(b,true).is_empty());
 }
 #[test] fn distinct_controllers_still_work_beside_known_vds(){
    let a=ep("ds5-112233445566","a",true);let b=ep("edge-998877665544","b",true);
    let mut v=ep("vds","v",false);v.virtual_usb=true;
    let m=select_paths(&[a,b.clone(),v.clone()],true,Some(&["112233445566".into()]));
    assert_eq!(m.len(),2);assert_eq!(m[&b.id],b);assert_eq!(m["vds"],v);
 }
 #[test] fn virtual_route_never_becomes_a_second_emulation_source(){
    let a=ep("a","1",true);let mut u=ep("virtual","2",false);u.virtual_usb=true;
    let m=select_paths(&[a,u],false,None);assert_eq!(m.len(),1);assert!(m["virtual"].virtual_usb);
 }
}
