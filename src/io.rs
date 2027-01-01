use std::{
    io,
    mem::zeroed,
    ptr::{null, null_mut},
};
use windows_sys::{
    core::GUID,
    Win32::{
        Devices::{DeviceAndDriverInstallation::*, HumanInterfaceDevice::*},
        Foundation::*,
        Storage::FileSystem::*,
        System::{Threading::*, IO::*},
    },
};
pub fn paths(g: GUID) -> Vec<String> {
    unsafe {
        let mut len = 0;
        if CM_Get_Device_Interface_List_SizeW(&mut len, &g, null(), 0) != 0 || len < 2 {
            return vec![];
        }
        let mut b = vec![0u16; len as usize];
        if CM_Get_Device_Interface_ListW(&g, null(), b.as_mut_ptr(), len, 0) != 0 {
            return vec![];
        }
        b.split(|&v| v == 0)
            .filter(|x| !x.is_empty())
            .map(String::from_utf16_lossy)
            .collect()
    }
}
pub fn pads() -> Vec<(String, bool)> {
    let mut g = GUID::from_u128(0);
    unsafe { HidD_GetHidGuid(&mut g) };
    let mut p: Vec<_> = paths(g)
        .into_iter()
        .filter_map(|s| {
            let n = s.to_lowercase();
            let bt = n.contains("00001124-")
                && n.contains("vid&0002054c")
                && (n.contains("pid&0ce6") || n.contains("pid&0df2"));
            if bt || n.contains("vid_054c&pid_0ce6&mi_03") || n.contains("vid_054c&pid_0df2&mi_03")
            {
                Some((s, bt))
            } else {
                None
            }
        })
        .collect();
    p.sort_by_key(|x| !x.1);
    p
}
pub struct Handle(pub HANDLE);
impl Drop for Handle {
    fn drop(&mut self) {
        unsafe {
            CloseHandle(self.0);
        }
    }
}
impl Handle {
    pub fn open(path: &str, write: bool) -> io::Result<Self> {
        let wide: Vec<_> = path.encode_utf16().chain(Some(0)).collect();
        let h = unsafe {
            CreateFileW(
                wide.as_ptr(),
                GENERIC_READ | if write { GENERIC_WRITE } else { 0 },
                FILE_SHARE_READ | FILE_SHARE_WRITE,
                null(),
                OPEN_EXISTING,
                FILE_FLAG_OVERLAPPED,
                null_mut(),
            )
        };
        if h == INVALID_HANDLE_VALUE {
            Err(io::Error::last_os_error())
        } else {
            Ok(Self(h))
        }
    }
    pub fn event() -> io::Result<Self> {
        let h = unsafe { CreateEventW(null(), 1, 0, null()) };
        if h.is_null() {
            Err(io::Error::last_os_error())
        } else {
            Ok(Self(h))
        }
    }
    // All buffers and OVERLAPPED remain live until completion, including cancellation.
    pub fn transfer(
        &self,
        event: &Handle,
        b: &mut [u8],
        write: bool,
        code: u32,
        ms: u32,
    ) -> io::Result<usize> {
        unsafe {
            let mut ov: OVERLAPPED = zeroed();
            ov.hEvent = event.0;
            ResetEvent(event.0);
            let mut n = 0;
            let p = b.as_mut_ptr();
            let l = b.len() as u32;
            let ok = if code != 0 {
                DeviceIoControl(self.0, code, p.cast(), l, null_mut(), 0, &mut n, &mut ov)
            } else if write {
                WriteFile(self.0, p, l, &mut n, &mut ov)
            } else {
                ReadFile(self.0, p, l, &mut n, &mut ov)
            };
            if ok == 0 {
                if GetLastError() != ERROR_IO_PENDING {
                    return Err(io::Error::last_os_error());
                }
                if WaitForSingleObject(event.0, ms) != WAIT_OBJECT_0 {
                    CancelIoEx(self.0, &ov);
                    GetOverlappedResult(self.0, &ov, &mut n, 1);
                    return Err(io::ErrorKind::TimedOut.into());
                }
                if GetOverlappedResult(self.0, &ov, &mut n, 0) == 0 {
                    return Err(io::Error::last_os_error());
                }
            }
            Ok(n as usize)
        }
    }
}
pub struct Pad {
    pub h: Handle,
    pub ev: Handle,
    pub bt: bool,
    pub writable: bool,
    pub edge: bool,
    pub out: usize,
    feature_len: usize,
}
impl Pad {
    pub fn open() -> Result<Self, String> {
        Self::preferred(false)
    }
    pub fn preferred(usb: bool) -> Result<Self, String> {
        let mut err = "Включи DualSense кнопкой PS или подключи кабель".to_string();
        for (path, bt) in pads() {
            if usb && bt {
                continue;
            }
            match Self::at(&path,bt) { Ok(d)=>return Ok(d),Err(e)=>err=e }
        }
        Err(err)
    }
    pub fn at(path:&str,bt:bool) -> Result<Self,String> {
        let (h, writable) = match Handle::open(&path, true) {
                Ok(h) => (h, true),
                Err(_) => match Handle::open(&path, false) {
                    Ok(h) => (h, false),
                    Err(e) => {
                        return Err(e.to_string());
                    }
                },
            };
            unsafe {
                let mut pp = 0;
                let mut caps: HIDP_CAPS = zeroed();
                if !HidD_GetPreparsedData(h.0, &mut pp) {
                    return Err("Not a DualSense gamepad interface".into());
                }
                let ok = HidP_GetCaps(pp, &mut caps);
                HidD_FreePreparsedData(pp);
                if ok != HIDP_STATUS_SUCCESS || caps.UsagePage != 1 || caps.Usage != 5 {
                    return Err("Not a DualSense gamepad interface".into());
                }
                HidD_SetNumInputBuffers(h.0, 8);
                let mut f = vec![0u8; (caps.FeatureReportByteLength as usize).max(41)];
                f[0] = 5;
                // A calibration request switches a Bluetooth pad from basic to enhanced reports.
                if bt {
                    HidD_GetFeature(h.0, f.as_mut_ptr().cast(), f.len() as u32);
                }
                return Ok(Self {
                    h,
                    ev: Handle::event().map_err(|e| e.to_string())?,
                    bt,
                    writable,
                    edge: path.to_lowercase().contains("0df2"),
                    out: caps.OutputReportByteLength as usize,
                    feature_len:usize::from(caps.FeatureReportByteLength),
                });
            }
    }
    pub fn verified(ep:&Endpoint) -> Result<Self,String> {
        let d=Self::at(&ep.path,ep.bt)?;
        if ep.stable {
            let addr=read_address(&d.h,d.feature_len,ep.bt);
            if addr.as_deref()!=ep.id.split_once('-').map(|(_,s)|s){return Err("Controller identity changed during enumeration".into());}
        }
        Ok(d)
    }
    pub fn send(&self, data: &mut Vec<u8>) -> Result<(), String> {
        if !self.writable {
            return Err("Контроллер доступен только для чтения".into());
        }
        let original = data.len();
        if self.bt && self.out > original {
            data.resize(self.out, 0);
        }
        let n = self
            .h
            .transfer(&self.ev, data, true, 0, 80)
            .map_err(|e| e.to_string())?;
        if n != data.len() && n != original {
            return Err(format!("HID: {n}/{} orig={original}", data.len()));
        }
        Ok(())
    }
}

// Confirm the emulated host controller even when the service control pipe is inaccessible.
pub fn usbip_pad(path: &str) -> bool {
    let Some(id) = path
        .strip_prefix(r"\\?\")
        .and_then(|s| s.split_once("#{"))
        .map(|(p, _)| p.replace("#", r"\"))
    else {
        return false;
    };
    let w: Vec<u16> = id.encode_utf16().chain(Some(0)).collect();
    let mut dev = 0;
    unsafe {
        if CM_Locate_DevNodeW(&mut dev, w.as_ptr(), 0) != 0 {
            return false;
        }
        for _ in 0..10 {
            let mut buf = [0u16; 128];
            let mut size = std::mem::size_of_val(&buf) as u32;
            if CM_Get_DevNode_Registry_PropertyW(
                dev,
                CM_DRP_SERVICE,
                null_mut(),
                buf.as_mut_ptr().cast(),
                &mut size,
                0,
            ) == 0
                && String::from_utf16_lossy(&buf)
                    .trim_end_matches('\0')
                    .eq_ignore_ascii_case("usbip2_ude")
            {
                return true;
            }
            let mut parent = 0;
            if CM_Get_Parent(&mut parent, dev, 0) != 0 {
                break;
            }
            dev = parent;
        }
    }
    false
}

#[derive(Clone, Debug, PartialEq,Eq)]
pub struct Endpoint { pub id:String,pub path:String,pub bt:bool,pub edge:bool,pub stable:bool,pub virtual_usb:bool }
impl Endpoint {
    pub fn discover(path:String,bt:bool)->Option<Self> {
        // A forwarded virtual USB DualSense is observable but is never a new emulation source.
        let virtual_usb=!bt && usbip_pad(&path);
        let h=Handle::open(&path,false).or_else(|_| Handle::open(&path,true)).ok()?;
        let mut pp = 0;
        let mut caps: HIDP_CAPS = unsafe { zeroed() };
        unsafe {
            if !HidD_GetPreparsedData(h.0,&mut pp) {return None;}
            let ok=HidP_GetCaps(pp,&mut caps);
            HidD_FreePreparsedData(pp);
            if ok != HIDP_STATUS_SUCCESS || caps.UsagePage!=1 || caps.Usage!=5 {return None;}
        }
        let edge=path.to_ascii_lowercase().contains("0df2");
        // Sony's read-only pairing info (0x09) carries the controller's own address, not the host.
        // Its 6 bytes have the same ordering on both transports. Do not merge on a display name.
        let addr=if virtual_usb {None}else{read_address(&h,usize::from(caps.FeatureReportByteLength),bt)};
        let (id,stable)=match addr {
            Some(a)=>(format!("{}-{a}",if edge {"edge"}else{"ds5"}),true),
            // Retain exact interface identity, never attach on a hash collision. This ID is kept locally.
            None=>(format!("endpoint:{}",path.to_ascii_lowercase()),false)
        };
        Some(Self {id,path,bt,edge,stable,virtual_usb})
    }
}
fn read_address(h:&Handle,len:usize,bt:bool)->Option<String> {
    let mut f=vec![0u8;len.clamp(20,4096)];f[0]=9;
    let ok=unsafe { HidD_GetFeature(h.0,f.as_mut_ptr().cast(),f.len() as u32) };
    if !ok || f[0]!=9 {return None;}
    if bt && crate::protocol::crc(0xa3,&f[..16]).to_le_bytes() != f[16..20] {return None;}
    own_address(&f[1..7])
}
fn own_address(v:&[u8])->Option<String> {
    if v.len()!=6||v.iter().all(|n|*n==0)||v.iter().all(|n|*n==255){return None;}
    Some(v.iter().rev().map(|&x|format!("{x:02x}")).collect())
}
#[test] fn controller_identity_is_not_a_model_or_port_number() {
    assert_eq!(own_address(&[6,5,4,3,2,1]).as_deref(),Some("010203040506"));
    assert!(own_address(&[0;6]).is_none());assert!(own_address(&[255;6]).is_none());
}

/// Only compare stable read-back MACs. vDS profiles can present a different model,
/// so do not use DS5 vs Edge, a friendly name or an enumerator position for ownership.
pub fn physical_mac(id:&str)->Option<&str> {
    let (prefix,s)=id.split_once('-')?;
    (matches!(prefix,"ds5"|"edge") && s.len()==12 && s.bytes().all(|c|c.is_ascii_hexdigit())
        && s!="000000000000" && !s.eq_ignore_ascii_case("ffffffffffff")).then_some(s)
}
pub fn vigem_allowed_id(id:&str,virtual_usb:bool,h:&serde_json::Value)->bool {
    if virtual_usb || h["bus"]!=true || h["virtualUsb"].as_bool().is_none() {return false;}
    if h["svc"]==4 && h["ready"]!=true && h["admin"]!=true{return false;}
    let Some(rows)=h["devices"].as_array() else{return false};
    let owned:Vec<_>=rows.iter().filter(|d|d["registered"]==true||d["connected"]==true).collect();
    if owned.is_empty() && h["virtualUsb"]==false {return true;}
    if h["ready"]!=true || owned.is_empty(){ return false;}
    let Some(mac)=physical_mac(id) else{return false;};
    owned.iter().all(|d| d["address"].as_str().is_some_and(|a|crate::bridge::address(a) &&
        !a.replace(':',"").eq_ignore_ascii_case(mac)))
}
pub fn vigem_allowed(e:&Endpoint,h:&serde_json::Value)->bool {vigem_allowed_id(&e.id,e.virtual_usb,h)}
fn idle_address(ep:&Endpoint,live:Option<&str>)->Result<u64,String>{
    if !ep.bt || ep.virtual_usb || !ep.stable{return Err("Idle disconnect requires native Bluetooth with a verified controller address".into());}
    let Some(s)=physical_mac(&ep.id) else{return Err("No verified native Bluetooth identity".into());};
    if live!=Some(s){return Err("Controller address changed; disconnect cancelled".into());}
    u64::from_str_radix(s,16).map_err(|_|"Invalid Bluetooth address".into())
}
/// Optional idle action. Windows BTH ioctl drops only this active link;
/// it does NOT remove pairing, disable a device, or write Bluetooth authentication data.
/// Called only after the user has opted into a timeout and the actor confirmed inactivity.
pub fn disconnect_idle_bluetooth(ep:&Endpoint,pad:&Pad)->Result<(),String> {
    use windows_sys::Win32::Devices::Bluetooth::*;
    if !ep.bt || !pad.bt || ep.virtual_usb || !ep.stable{return Err("Native Bluetooth with a verified identity is required".into());}
    let value=idle_address(ep,read_address(&pad.h,pad.feature_len,true).as_deref())?;
    let par=BLUETOOTH_FIND_RADIO_PARAMS{dwSize:std::mem::size_of::<BLUETOOTH_FIND_RADIO_PARAMS>() as u32};
    unsafe {
        struct Find(HBLUETOOTH_RADIO_FIND);
        impl Drop for Find{fn drop(&mut self){unsafe {BluetoothFindRadioClose(self.0);}}}
        let mut raw=null_mut();let f=BluetoothFindFirstRadio(&par,&mut raw);
        if f.is_null(){return Err(format!("No available Bluetooth radio: {}",io::Error::last_os_error()));}
        let find=Find(f);
        loop {
            let radio=Handle(raw);
            let mut info=BLUETOOTH_DEVICE_INFO::default();
            info.dwSize=std::mem::size_of_val(&info) as u32;info.Address.Anonymous.ullLong=value;
            if BluetoothGetDeviceInfo(radio.0,&mut info)==0 && info.Address.Anonymous.ullLong==value && info.fConnected!=0 && info.fAuthenticated!=0 {
                let mut bytes=0; const DISCONNECT:u32=(0x41<<16)|(3<<2);
                if DeviceIoControl(radio.0,DISCONNECT,(&value as *const u64).cast(),8,null_mut(),0,&mut bytes,null_mut())==0{
                    return Err(format!("Bluetooth disconnect: {}",io::Error::last_os_error()));
                }
                return Ok(());
            }
            drop(radio);raw=null_mut();
            if BluetoothFindNextRadio(find.0,&mut raw)==0{break;}
        }
    }
    Err("The authenticated controller is not connected on an accessible Windows radio".into())
}
#[test] fn idle_disconnect_requires_matching_controller_and_direct_bt(){
    let mut e=Endpoint{id:"ds5-123456789abc".into(),path:String::new(),bt:true,edge:false,stable:true,virtual_usb:false};
    assert_eq!(idle_address(&e,Some("123456789abc")).unwrap(),0x123456789abc);
    assert!(idle_address(&e,Some("123456789abd")).is_err());assert!(idle_address(&e,None).is_err());
    e.virtual_usb=true;assert!(idle_address(&e,Some("123456789abc")).is_err());
    e.virtual_usb=false;e.bt=false;assert!(idle_address(&e,Some("123456789abc")).is_err());
}
#[test] fn claimed_controllers_and_unknown_vds_are_excluded(){
    let mut h=serde_json::json!({"bus":true,"svc":4,"ready":true,"virtualUsb":true,
      "devices":[{"address":"ab:cd:ef:00:00:11","registered":true}]});
    assert!(!vigem_allowed_id("ds5-abcdef000011",false,&h));
    assert!(vigem_allowed_id("edge-abcdef000012",false,&h));
    assert!(!vigem_allowed_id("endpoint:99",false,&h));
    assert!(!vigem_allowed_id("edge-abcdef000012",true,&h));
    h["ready"]=false.into();assert!(!vigem_allowed_id("edge-abcdef000012",false,&h));
    h["ready"]=true.into();h["devices"]=serde_json::json!([]);assert!(!vigem_allowed_id("edge-abcdef000012",false,&h));
}
