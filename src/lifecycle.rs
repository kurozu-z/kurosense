use crate::{profiles::{read_json,write_atomic_json},protocol::State};
use raw_window_handle::{HasWindowHandle, RawWindowHandle};
use serde_json::{json,Value};
use std::{
    io,
    path::Path,
    ptr::{null,null_mut},
    sync::{atomic::{AtomicBool,Ordering},mpsc,Arc},
    thread,
    time::{Duration,Instant},
};
use windows_sys::Win32::{
    Foundation::*,
    System::{LibraryLoader::GetModuleHandleW, Registry::*},
    UI::{Shell::*,WindowsAndMessaging::*},
};

#[derive(Debug,Clone,Default,PartialEq,Eq)]
pub struct Preferences {
    pub minimize_to_tray:bool,
    pub close_to_tray:bool,
    pub start_hidden:bool,
    pub idle_minutes:Option<u32>,
}
impl Preferences {
    pub fn load(root:&Path)->Result<Self,String>{
        match read_json(&root.join("lifecycle.json"))?{
            Some(v)=>Self::parse(&v),
            None=>Ok(Self::default()),
        }
    }
    pub fn save(&self,root:&Path)->Result<(),String>{
        let value=self.json(); Self::parse(&value)?;
        write_atomic_json(&root.join("lifecycle.json"),&value)
    }
    fn json(&self)->Value{
        json!({"version":1,"minimizeToTray":self.minimize_to_tray,"closeToTray":self.close_to_tray,
            "startHidden":self.start_hidden,"idleMinutes":self.idle_minutes})
    }
    fn parse(v:&Value)->Result<Self,String>{
        let bad=||"Неизвестный формат настроек приложения.".to_owned();
        if v["version"].as_u64()!=Some(1){return Err(bad());}
        let idle_minutes=match v.get("idleMinutes"){
            Some(Value::Null)=>None,
            Some(n)=>Some(n.as_u64().filter(|v|(1..=120).contains(v)).ok_or_else(bad)? as u32),
            None=>return Err(bad()),
        };
        Ok(Self{
            minimize_to_tray:v["minimizeToTray"].as_bool().ok_or_else(bad)?,
            close_to_tray:v["closeToTray"].as_bool().ok_or_else(bad)?,
            start_hidden:v["startHidden"].as_bool().ok_or_else(bad)?,
            idle_minutes,
        })
    }
}

const RUN_KEY:&str=r"Software\Microsoft\Windows\CurrentVersion\Run";
const RUN_NAME:&str="KuroSense";
pub const START_HIDDEN_ARG:&str="--start-in-tray";
fn wide(s:&str)->Vec<u16>{s.encode_utf16().chain(Some(0)).collect()}
fn winerr(code:u32)->String{io::Error::from_raw_os_error(code as i32).to_string()}

#[derive(Debug,Clone,Copy,PartialEq,Eq)]
pub enum AutorunStatus { Disabled, Enabled{start_hidden:bool}, Other }
fn run_command(exe:&Path,start_hidden:bool)->Result<String,String>{
    let path=exe.to_str().ok_or("Путь программы содержит неподдерживаемые символы.")?;
    if !exe.is_absolute()||path.contains('"')||path.chars().any(char::is_control)
        ||!exe.extension().and_then(|e|e.to_str()).is_some_and(|s|s.eq_ignore_ascii_case("exe")){
        return Err("Некорректный путь к EXE KuroSense.".into());
    }
    Ok(format!("\"{path}\"{}",if start_hidden{" --start-in-tray"}else{""}))
}
fn classify_command(value:Option<&str>,exe:&Path)->Result<AutorunStatus,String>{
    let visible=run_command(exe,false)?;
    let hidden=run_command(exe,true)?;
    Ok(match value{
        None=>AutorunStatus::Disabled,
        Some(s) if s.eq_ignore_ascii_case(&visible)=>AutorunStatus::Enabled{start_hidden:false},
        Some(s) if s.eq_ignore_ascii_case(&hidden)=>AutorunStatus::Enabled{start_hidden:true},
        _=>AutorunStatus::Other,
    })
}
pub fn autorun_status(exe:&Path)->Result<AutorunStatus,String>{
    let key=wide(RUN_KEY);let name=wide(RUN_NAME);
    unsafe{
        let mut bytes=0;
        let mut ty=0;
        let code=RegGetValueW(HKEY_CURRENT_USER,key.as_ptr(),name.as_ptr(),RRF_RT_REG_SZ|RRF_NOEXPAND,
            &mut ty,null_mut(),&mut bytes);
        if code==ERROR_FILE_NOT_FOUND{return classify_command(None,exe);}
        if code==ERROR_UNSUPPORTED_TYPE{return Ok(AutorunStatus::Other);}
        if code!=ERROR_SUCCESS{return Err(winerr(code));}
        if bytes==0||bytes>65536||bytes%2!=0{return Ok(AutorunStatus::Other);}
        let mut data=vec![0u16;(bytes/2) as usize];
        let code=RegGetValueW(HKEY_CURRENT_USER,key.as_ptr(),name.as_ptr(),RRF_RT_REG_SZ|RRF_NOEXPAND,
            &mut ty,data.as_mut_ptr().cast(),&mut bytes);
        if code!=ERROR_SUCCESS{return Err(winerr(code));}
        let n=(bytes/2) as usize;
        if n==0||n>data.len()||data[n-1]!=0{return Ok(AutorunStatus::Other);}
        let Some(value)=String::from_utf16(&data[..n-1]).ok() else{return Ok(AutorunStatus::Other);};
        classify_command(Some(&value),exe)
    }
}
/// Call only from the user's explicit Start with Windows setting, never during load.
/// Refuse to overwrite or remove an unexpected command belonging to another install.
pub fn set_autorun(exe:&Path,enabled:bool,start_hidden:bool)->Result<(),String>{
    let status=autorun_status(exe)?;
    if status==AutorunStatus::Other{return Err("В автозапуске уже указан другой путь KuroSense. Проверь запись в настройках Windows.".into());}
    if !enabled&&status==AutorunStatus::Disabled{return Ok(());}
    if enabled&&status==(AutorunStatus::Enabled{start_hidden}){return Ok(());}
    let key=wide(RUN_KEY);let name=wide(RUN_NAME);
    let command=wide(&run_command(exe,start_hidden)?);
    unsafe{
        let mut h=null_mut();
        let code=if enabled{
            RegCreateKeyExW(HKEY_CURRENT_USER,key.as_ptr(),0,null(),REG_OPTION_NON_VOLATILE,
                KEY_SET_VALUE,null(),&mut h,null_mut())
        }else{RegOpenKeyExW(HKEY_CURRENT_USER,key.as_ptr(),0,KEY_SET_VALUE,&mut h)};
        if code==ERROR_FILE_NOT_FOUND&&!enabled{return Ok(());}
        if code!=ERROR_SUCCESS{return Err(winerr(code));}
        let result=if enabled{
            RegSetValueExW(h,name.as_ptr(),0,REG_SZ,command.as_ptr().cast(),(command.len()*2) as u32)
        }else{RegDeleteValueW(h,name.as_ptr())};
        RegCloseKey(h);
        if result!=ERROR_SUCCESS&&!(result==ERROR_FILE_NOT_FOUND&&!enabled){return Err(winerr(result));}
    }
    // Readback ensures the setting shown in UI agrees with the actual Run value.
    let expected=if enabled{AutorunStatus::Enabled{start_hidden}}else{AutorunStatus::Disabled};
    if autorun_status(exe)?!=expected{return Err("Windows не подтвердил изменение автозапуска.".into());}
    Ok(())
}

#[derive(Default,Debug)]
pub struct IdleTracker{
    last_activity:Option<Instant>,
    last_seen:Option<Instant>,
    fired:bool,
}
impl IdleTracker{
    pub fn reset(&mut self){*self=Self::default();}
    pub fn observe(&mut self,s:&State,now:Instant){
        // Valid HID reports can arrive hundreds of times a second without player input.
        // Use decoded controls, meaningful motion and held input, not packet arrival.
        let moving=s.axes.iter().any(|a|a.abs_diff(128)>14)
            ||s.triggers.iter().any(|v|*v>5)
            ||s.keys[0]&15<=7 ||s.keys[0]&0xf0!=0 ||s.keys[1]!=0 ||s.keys[2]&7!=0
            ||s.touches.iter().any(Option::is_some) ||s.touch.is_some()
            ||s.gyro.iter().any(|n|n.unsigned_abs()>66); // >4 degrees/sec, above measured noise
        let restarted=self.last_seen.is_none_or(|prev|now.saturating_duration_since(prev)>Duration::from_secs(2));
        self.last_seen=Some(now);
        if restarted||moving||self.last_activity.is_none(){self.last_activity=Some(now);self.fired=false;}
    }
    pub fn idle_for(&self,now:Instant)->Option<Duration>{
        let last=self.last_seen?;
        if now.saturating_duration_since(last)>Duration::from_secs(2){return None;}
        Some(now.saturating_duration_since(self.last_activity?))
    }
    /// Single eligibility event per inactive period; does not send any HID/BT command.
    /// Transport must affirm that its supported explicit disconnect operation is safe.
    pub fn take_timeout(&mut self,now:Instant,minutes:Option<u32>,transport_supported:bool)->bool{
        let Some(minutes)=minutes.filter(|m|(1..=120).contains(m)) else{return false;};
        if !transport_supported||self.fired{return false;}
        if self.idle_for(now).is_some_and(|elapsed|elapsed>=Duration::from_secs(u64::from(minutes)*60)){
            self.fired=true;return true;
        }
        false
    }
}

#[derive(Clone,Copy,Debug,PartialEq,Eq)]
pub enum TrayEvent { Restore, Exit }
const TRAY_MESSAGE:u32=WM_APP+41;
const KEY_SELECT:u32=NIN_SELECT|NINF_KEY;
const OPEN_MENU:usize=1;
const EXIT_MENU:usize=2;

struct TrayState {
    target:isize,
    icon:HICON,
    open_label:Vec<u16>,
    exit_label:Vec<u16>,
    taskbar_created:u32,
    events:mpsc::Sender<TrayEvent>,
    ready:Arc<AtomicBool>,
    ctx:eframe::egui::Context,
}
impl TrayState{
    fn event(&self,event:TrayEvent){
        // Native restoration is necessary even if the hidden egui viewport is not rendering.
        let target=self.target as HWND;
        unsafe{
            if IsWindow(target)!=0{
                ShowWindowAsync(target,SW_RESTORE);
                ShowWindowAsync(target,SW_SHOW);
                SetForegroundWindow(target);
            }
        }
        let _=self.events.send(event);
        self.ctx.request_repaint();
    }
    fn data(&self,hwnd:HWND)->NOTIFYICONDATAW{
        let mut n=NOTIFYICONDATAW::default();
        n.cbSize=std::mem::size_of::<NOTIFYICONDATAW>() as u32;
        n.hWnd=hwnd; n.uID=1;
        n.uFlags=NIF_ICON|NIF_TIP|NIF_MESSAGE;
        n.uCallbackMessage=TRAY_MESSAGE;
        n.hIcon=self.icon;
        for (dst,src) in n.szTip.iter_mut().zip("KuroSense".encode_utf16()){*dst=src;}
        n
    }
    fn install(&self,hwnd:HWND)->bool{
        let mut data=self.data(hwnd);
        let added=unsafe{Shell_NotifyIconW(NIM_ADD,&data)!=0};
        if added{
            data.Anonymous.uVersion=NOTIFYICON_VERSION_4;
            unsafe{Shell_NotifyIconW(NIM_SETVERSION,&data);}
        }
        self.ready.store(added,Ordering::Release);
        added
    }
    fn remove(&self,hwnd:HWND){
        self.ready.store(false,Ordering::Release);
        unsafe{Shell_NotifyIconW(NIM_DELETE,&self.data(hwnd));}
    }
    fn menu(&self,hwnd:HWND){
        unsafe{
            let menu=CreatePopupMenu();
            if menu.is_null(){self.event(TrayEvent::Restore);return;}
            let open=&self.open_label;
            let exit=&self.exit_label;
            AppendMenuW(menu,MF_STRING,OPEN_MENU,open.as_ptr());
            AppendMenuW(menu,MF_STRING,EXIT_MENU,exit.as_ptr());
            let mut pt:POINT=std::mem::zeroed();
            GetCursorPos(&mut pt);
            SetForegroundWindow(hwnd);
            let choice=TrackPopupMenu(menu,TPM_RETURNCMD|TPM_NONOTIFY|TPM_RIGHTBUTTON,pt.x,pt.y,0,hwnd,null());
            DestroyMenu(menu);
            PostMessageW(hwnd,WM_NULL,0,0);
            match choice as usize {OPEN_MENU=>self.event(TrayEvent::Restore),EXIT_MENU=>self.event(TrayEvent::Exit),_=>{}}
        }
    }
}
unsafe extern "system" fn tray_proc(hwnd:HWND,message:u32,w:WPARAM,l:LPARAM)->LRESULT{
    if message==WM_NCCREATE{
        let cs=&*(l as *const CREATESTRUCTW);
        SetWindowLongPtrW(hwnd,GWLP_USERDATA,cs.lpCreateParams as isize);
    }
    let raw=GetWindowLongPtrW(hwnd,GWLP_USERDATA) as *const TrayState;
    if let Some(state)=raw.as_ref(){
        if message==state.taskbar_created&&message!=0{
            // Explorer restart. If the icon can't be restored, bring the app back.
            if !state.install(hwnd){state.event(TrayEvent::Restore);}
            return 0;
        }
        if message==TRAY_MESSAGE{
            let event=(l as u32)&0xffff;
            match event{
                WM_LBUTTONUP|WM_LBUTTONDBLCLK|NIN_SELECT|KEY_SELECT=>state.event(TrayEvent::Restore),
                WM_RBUTTONUP|WM_CONTEXTMENU=>state.menu(hwnd),
                _=>{},
            }
            return 0;
        }
        if message==WM_DESTROY{
            state.remove(hwnd);
            PostQuitMessage(0);
            return 0;
        }
        if message==WM_NCDESTROY{SetWindowLongPtrW(hwnd,GWLP_USERDATA,0);}
    }
    DefWindowProcW(hwnd,message,w,l)
}
fn tray_thread(
    target:isize,ctx:eframe::egui::Context,events:mpsc::Sender<TrayEvent>,
    ready:Arc<AtomicBool>,init:mpsc::Sender<Result<isize,String>>,open_label:Vec<u16>,exit_label:Vec<u16>
){
    unsafe{
        let module=GetModuleHandleW(null());
        let class=wide("KuroSenseNativeTrayWindow");
        let mut wc:WNDCLASSW=std::mem::zeroed();
        wc.lpfnWndProc=Some(tray_proc);wc.hInstance=module;wc.lpszClassName=class.as_ptr();
        if RegisterClassW(&wc)==0{let _=init.send(Err(io::Error::last_os_error().to_string()));return;}
        // Icon resource 1 is the approved multi-size KuroSense icon linked by build.rs.
        let mut icon=LoadIconW(module,1usize as *const u16);
        if icon.is_null(){icon=LoadIconW(null_mut(),IDI_APPLICATION);}
        let state=Box::new(TrayState{
            target,icon,taskbar_created:RegisterWindowMessageW(wide("TaskbarCreated").as_ptr()),
            events,ready,ctx,open_label,exit_label
        });
        let hwnd=CreateWindowExW(WS_EX_TOOLWINDOW,class.as_ptr(),wide("").as_ptr(),WS_OVERLAPPED,
            0,0,0,0,null_mut(),null_mut(),module,(&*state as *const TrayState).cast());
        if hwnd.is_null(){
            let _=init.send(Err(io::Error::last_os_error().to_string()));
            UnregisterClassW(class.as_ptr(),module);
            return;
        }
        let ok=!icon.is_null()&&state.install(hwnd);
        let acknowledged=init.send(if ok{Ok(hwnd as isize)}else{Err("Windows не создал значок в трее.".into())}).is_ok();
        if ok&&acknowledged{
            let mut msg:MSG=std::mem::zeroed();
            loop{
                let n=GetMessageW(&mut msg,null_mut(),0,0);
                if n<=0{break;}
                TranslateMessage(&msg);DispatchMessageW(&msg);
            }
        }
        if IsWindow(hwnd)!=0{DestroyWindow(hwnd);}
        state.ready.store(false,Ordering::Release);
        UnregisterClassW(class.as_ptr(),module);
    }
}

pub struct Tray{
    hwnd:isize,target:isize,ready:Arc<AtomicBool>,
    events:mpsc::Receiver<TrayEvent>,thread:Option<thread::JoinHandle<()>>,
}
impl Tray{
    /// Create on demand in the real desktop app only, not in --smoke/test modes.
    pub fn new<T:HasWindowHandle+?Sized>(window:&T,ctx:&eframe::egui::Context)->Result<Self,String>{
        Self::new_localized(window,ctx,"Open KuroSense","Exit")
    }
    /// Labels supplied by the UI; the native menu thread does not read localization state.
    pub fn new_localized<T:HasWindowHandle+?Sized>(window:&T,ctx:&eframe::egui::Context,open_label:&str,exit_label:&str)->Result<Self,String>{
        let raw=window.window_handle().map_err(|e|e.to_string())?.as_raw();
        let RawWindowHandle::Win32(h)=raw else{return Err("Трей доступен только в Windows.".into());};
        let target=h.hwnd.get();
        let (events,rx)=mpsc::channel();
        let (init,wait)=mpsc::channel();
        let ready=Arc::new(AtomicBool::new(false));
        let r=Arc::clone(&ready);
        let ctx=ctx.clone();
        let open_label=wide(open_label); let exit_label=wide(exit_label);
        let thread=thread::spawn(move||tray_thread(target,ctx,events,r,init,open_label,exit_label));
        match wait.recv_timeout(Duration::from_secs(4)){
            Ok(Ok(hwnd))=>Ok(Self{hwnd,target,ready,events:rx,thread:Some(thread)}),
            Ok(Err(e))=>{let _=thread.join();Err(e)},
            Err(_)=>{drop(wait);Err("Трей Windows не ответил. Окно оставлено открытым.".into())},
        }
    }
    pub fn is_ready(&self)->bool{self.ready.load(Ordering::Acquire)}
    pub fn hide(&self)->bool{
        if !self.is_ready(){return false;}
        unsafe{ShowWindowAsync(self.target as HWND,SW_HIDE)!=0}
    }
    pub fn poll(&self)->Option<TrayEvent>{self.events.try_recv().ok()}
}
impl Drop for Tray{
    fn drop(&mut self){
        // Exiting through the real eframe path lets its worker close devices normally.
        unsafe{
            PostMessageW(self.hwnd as HWND,WM_CANCELMODE,0,0);
            PostMessageW(self.hwnd as HWND,WM_CLOSE,0,0);
        }
        if let Some(thread)=self.thread.take(){let _=thread.join();}
    }
}

#[cfg(test)]
mod tests{
    use super::*;
    #[test]
    fn lifecycle_preferences_safe_and_versioned(){
        let p=Preferences::default();
        assert!(!p.minimize_to_tray&&!p.close_to_tray&&!p.start_hidden&&p.idle_minutes.is_none());
        assert_eq!(Preferences::parse(&p.json()).unwrap(),p);
        assert!(Preferences::parse(&json!({"version":9})).is_err());
        let mut bad=p.json();bad["idleMinutes"]=json!(0);assert!(Preferences::parse(&bad).is_err());
    }
    #[test]
    fn autorun_command_is_quoted_and_exact_no_registry_access(){
        let p=Path::new(r"C:\Music Apps\KuroSense.exe");
        assert_eq!(classify_command(None,p).unwrap(),AutorunStatus::Disabled);
        let c=run_command(p,true).unwrap();
        assert_eq!(c,r#""C:\Music Apps\KuroSense.exe" --start-in-tray"#);
        assert_eq!(classify_command(Some(&c),p).unwrap(),AutorunStatus::Enabled{start_hidden:true});
        assert_eq!(classify_command(Some("cmd.exe /c test"),p).unwrap(),AutorunStatus::Other);
        assert!(run_command(Path::new("KuroSense.exe"),true).is_err());
    }
    fn neutral()->State{State{axes:[128;4],keys:[8,0,0],gyro:[-7,5,1],..Default::default()}}
    #[test]
    fn idle_tracks_actual_input_and_never_power_off_stale_or_unsupported(){
        let mut idle=IdleTracker::default();let t=Instant::now();
        let mut s=neutral();
        for n in 0..=60{idle.observe(&s,t+Duration::from_secs(n));}
        assert!(!idle.take_timeout(t+Duration::from_secs(60),Some(1),false));
        assert!(!idle.take_timeout(t+Duration::from_secs(60),None,true));
        assert!(idle.take_timeout(t+Duration::from_secs(60),Some(1),true));
        assert!(!idle.take_timeout(t+Duration::from_secs(61),Some(1),true));
        s.axes[0]=200;idle.observe(&s,t+Duration::from_secs(61));
        assert_eq!(idle.idle_for(t+Duration::from_secs(61)),Some(Duration::ZERO));
        assert!(!idle.take_timeout(t+Duration::from_secs(120),Some(1),true)); // stale
        s=neutral();idle.observe(&s,t+Duration::from_secs(121)); // reconnect
        assert_eq!(idle.idle_for(t+Duration::from_secs(121)),Some(Duration::ZERO));
        for n in 122..=181{idle.observe(&s,t+Duration::from_secs(n));}
        assert!(idle.take_timeout(t+Duration::from_secs(181),Some(1),true));
        idle.reset();assert!(idle.idle_for(t).is_none());
    }
}

