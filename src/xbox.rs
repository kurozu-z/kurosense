use crate::io::{paths, Handle};
use std::io;
use windows_sys::{
    core::GUID,
    Win32::{
        Foundation::*,
        System::{Threading::*, IO::*},
    },
};
const BUS: GUID = GUID::from_u128(0x96e42b22_f5e9_42f8_b043_ed0f932f014f);
const fn ctl(n: u32) -> u32 {
    (0x2a << 16) | (2 << 14) | ((0x801 + n) << 2)
}
pub fn installed() -> bool {
    !paths(BUS).is_empty()
}
// Bus ABI: nefarius/ViGEmClient include/ViGEm/km/BusShared.h and Common.h.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind { Xbox, Ds4 }
impl Kind {
    pub fn name(self) -> &'static str { match self { Self::Xbox=>"xbox", Self::Ds4=>"ds4" } }
    fn plug(self,id:u32)->[u8;16] {
        let mut b=message::<16>(id);
        match self {
            Self::Xbox=>b[12..].copy_from_slice(&[0x5e,4,0x8e,2]),
            Self::Ds4=>{ b[8]=2; b[12..].copy_from_slice(&[0x4c,5,0xc4,5]); }
        }
        b
    }
}
struct Notice {
    ov: OVERLAPPED,
    b: [u8; 16],
    event: Handle,
    pending: bool,
}
pub struct Xbox {
    pub kind: Kind,
    started: std::time::Instant,
    counter:u8,
    bus: Handle,
    ev: Handle,
    id: u32,
    notify: Box<Notice>,
}
// ViGEmBus 1.21.442 / ViGEmClient Shared.h: DS4_REPORT_EX is 63 bytes,
// and DS4_SUBMIT_REPORT_EX itself is packed to 1-byte alignment (8+63=71).
const DS4_EX_REQUEST:usize=8+63;
#[derive(Debug,PartialEq,Eq)]
enum Submission { Delivered, WaitingForReader }
fn submitted(_kind:Kind,result:io::Result<usize>)->io::Result<Submission> {
    match result {
        Ok(_)=>Ok(Submission::Delivered),
        // ViGEm checks the buffer/target first, then WdfIoQueueRetrieveNextRequest.
        // STATUS_NO_MORE_ENTRIES maps to ERROR_NO_MORE_ITEMS. A game/OS reader may
        // not have queued its next USB input request yet. This is not a failed target.
        Err(e) if e.raw_os_error()==Some(ERROR_NO_MORE_ITEMS as i32)=>Ok(Submission::WaitingForReader),
        Err(e)=>Err(e),
    }
}
fn step_error(stage:&str,e:io::Error)->io::Error {
    io::Error::new(e.kind(),format!("{stage}: {e}"))
}
fn message<const N: usize>(id: u32) -> [u8; N] {
    let mut a = [0; N];
    a[..4].copy_from_slice(&(N as u32).to_le_bytes());
    a[4..8].copy_from_slice(&id.to_le_bytes());
    a
}
impl Xbox {
    pub fn connect() -> io::Result<Self> { Self::connect_kind(Kind::Xbox) }
    pub fn connect_kind(kind: Kind) -> io::Result<Self> {
        let path = paths(BUS)
            .into_iter()
            .next()
            .ok_or_else(|| io::Error::other("Нет ViGEmBus"))?;
        let bus = Handle::open(&path, true)?;
        let ev = Handle::event()?;
        let notify = Box::new(Notice {
            ov: unsafe { std::mem::zeroed() },
            b: [0; 16],
            event: Handle::event()?,
            pending: false,
        });
        bus.transfer(&ev, &mut message::<8>(1), true, ctl(2), 300)
            .map_err(|e|step_error("ViGEm version check",e))?;
        let mut last=None;
        for id in 1..=16 {
            let mut plugin = kind.plug(id);
            match bus.transfer(&ev, &mut plugin, true, ctl(0), 300) {
                Ok(_)=>{
                    let mut pad = Self {kind, started:std::time::Instant::now(),counter:0,bus,ev,id,notify};
                    pad.bus.transfer(&pad.ev,&mut message::<8>(id),true,ctl(3),3500)
                        .map_err(|e|step_error("Virtual controller ready",e))?;
                    // Verify target and report ABI before acknowledging activation.
                    // WaitingForReader is expected for DS4 when no input read is queued.
                    pad.submit(&neutral_state(),0).map_err(|e|step_error("Initial virtual controller report",e))?;
                    return Ok(pad);
                }
                Err(e)=>{
                    // A timeout/hardware error is not a serial number collision.
                    if e.kind()==io::ErrorKind::TimedOut {return Err(step_error("ViGEm plug-in",e));}
                    if matches!(e.raw_os_error(),Some(5|6|21|31|50|1167)) {return Err(step_error("ViGEm plug-in",e));}
                    last=Some(e);
                }
            }
        }
        Err(step_error("ViGEm plug-in",last.unwrap_or_else(||io::Error::other("No free target ID"))))
    }
    fn submit(&mut self,state:&crate::protocol::State, dead:u8)->io::Result<Submission> {
        if self.kind==Kind::Xbox {
            let mut b=message::<20>(self.id);b[8..].copy_from_slice(&state.xbox(dead));
            return submitted(self.kind,self.bus.transfer(&self.ev,&mut b,true,ctl(0x201),100));
        }
        let ticks=(self.started.elapsed().as_micros()*3/16) as u16;
        let mut b=ds4_report(self.id,state,dead,self.counter,ticks);
        self.counter=self.counter.wrapping_add(1);
        submitted(self.kind,self.bus.transfer(&self.ev,&mut b,true,ctl(0x202),100))
    }
    pub fn state(&mut self,state:&crate::protocol::State,dead:u8)->io::Result<Option<[u8;2]>> {
        self.submit(state,dead)?;
        self.notification()
    }
    pub fn neutral(&mut self)->io::Result<()> {
        // Do not preserve a disconnected physical pad's last pressed virtual buttons
        // across handoff unless the driver accepted a neutral report.
        let deadline=std::time::Instant::now()+std::time::Duration::from_millis(80);
        loop {
            match self.submit(&neutral_state(),0)? {
                Submission::Delivered=>return Ok(()),
                Submission::WaitingForReader if std::time::Instant::now()<deadline=>{
                    std::thread::sleep(std::time::Duration::from_millis(4));
                }
                _=>return Err(io::Error::new(io::ErrorKind::TimedOut,"No reader to accept neutral virtual controller report"))
            }
        }
    }
    pub fn update(&mut self, report: [u8; 12]) -> io::Result<Option<[u8; 2]>> {
        let mut buf=message::<20>(self.id);buf[8..].copy_from_slice(&report);
        submitted(self.kind,self.bus.transfer(&self.ev,&mut buf,true,ctl(0x201),100))?;
        self.notification()
    }
    fn notification(&mut self)->io::Result<Option<[u8;2]>> {
        let (len,code)= if self.kind==Kind::Xbox {(12,ctl(0x200)|0x4000)}else{(16,ctl(0x203))};
        let n = &mut *self.notify;
        unsafe {
            let mut count = 0;
            if n.pending {
                if WaitForSingleObject(n.event.0, 0) != WAIT_OBJECT_0 {
                    return Ok(None);
                }
                n.pending = false;
                if GetOverlappedResult(self.bus.0, &n.ov, &mut count, 0) == 0 {
                    return Ok(None);
                }
            } else {
                n.b = message(self.id);
                n.b[..4].copy_from_slice(&u32::to_le_bytes(len));
                n.ov = std::mem::zeroed();
                n.ov.hEvent = n.event.0;
                ResetEvent(n.event.0);
                let p = n.b.as_mut_ptr().cast();
                if DeviceIoControl(
                    self.bus.0,
                    code,
                    p,
                    len,
                    p,
                    len,
                    &mut count,
                    &mut n.ov,
                ) == 0
                {
                    n.pending = GetLastError() == ERROR_IO_PENDING;
                    return Ok(None);
                }
            }
            Ok((count >= 10 && u32::from_le_bytes(n.b[4..8].try_into().unwrap())==self.id).then_some(if self.kind==Kind::Xbox{[n.b[8],n.b[9]]}else{[n.b[9],n.b[8]]}))
        }
    }
}
impl Drop for Xbox {
    fn drop(&mut self) {
        if self.notify.pending {
            unsafe {
                let mut count = 0;
                CancelIoEx(self.bus.0, &self.notify.ov);
                GetOverlappedResult(self.bus.0, &self.notify.ov, &mut count, 1);
            }
        }
        let _ = self
            .bus
            .transfer(&self.ev, &mut message::<8>(self.id), true, ctl(1), 300);
    }
}
#[test]
fn layout() {
    assert_eq!(ctl(0), 0x2aa004);
    assert_eq!(ctl(0x201), 0x2aa808);
    assert_eq!(message::<8>(1), [8, 0, 0, 0, 1, 0, 0, 0])
}

// DS4_REPORT_EX is a packed 63-byte payload in a packed 71-byte request.
fn neutral_state()->crate::protocol::State {
    crate::protocol::State{axes:[128;4],keys:[8,0,0],..Default::default()}
}
fn ds4_report(id:u32,s:&crate::protocol::State,dead:u8,n:u8,ticks:u16)->[u8;DS4_EX_REQUEST] {
    let mut b=message::<DS4_EX_REQUEST>(id);
    let r=&mut b[8..];
    for (dst,x) in r[..4].iter_mut().zip(s.axes) {
        let x=i32::from(x)-128; let span=if x<0 {128}else{127}; let d=i32::from(dead.min(60));
        *dst=(128+x.signum()*(x.abs()-d).max(0)*span/(span-d)) as u8;
    }
    r[4]=(s.keys[0]&0xf0) | (s.keys[0]&15).min(8);
    r[5]=s.keys[1]; r[6]=(s.keys[2]&3)|(n<<2);
    r[7..9].copy_from_slice(&s.triggers);r[9..11].copy_from_slice(&ticks.to_le_bytes());
    r[11]=s.battery.unwrap_or(0).min(100)*2;
    for i in 0..3 {
        r[12+i*2..14+i*2].copy_from_slice(&s.gyro[i].to_le_bytes());
        r[18+i*2..20+i*2].copy_from_slice(&s.accel[i].to_le_bytes());
    }
    r[29]=s.battery.unwrap_or(0).min(100)/10 | if s.charging {16} else {0};
    r[32]=1; r[33]=n;
    for (i,f) in s.touches.iter().enumerate() {
        let k=34+i*4;r[k]=0x80;
        if let Some(f)=f {
            let x=f.x.min(1919);let y=(u32::from(f.y.min(1079))*941/1079) as u16;
            r[k]=f.id&127;r[k+1]=x as u8;r[k+2]=((x>>8) as u8)|((y as u8)<<4);r[k+3]=(y>>4) as u8;
        }
    }
    b
}
#[test] fn ds4_vigem_abi_neutral_and_controls() {
    let s=crate::protocol::State{axes:[0,128,255,130],keys:[0xab,0x91,0xff],triggers:[80,130],..Default::default()};
    let b=ds4_report(4,&s,10,1,0x1234);assert_eq!(b.len(),71);assert_eq!(&b[..8],&[71,0,0,0,4,0,0,0]);
    assert_eq!(&b[8..19],&[0,128,255,128,0xa8,0x91,7,80,130,0x34,0x12]);
    assert_eq!(b[42],128);assert_eq!(b[46],128);
    assert_eq!(&Kind::Ds4.plug(5)[8..],&[2,0,0,0,0x4c,5,0xc4,5]);
    assert_ne!(Kind::Ds4.plug(5),Kind::Xbox.plug(5));
}

#[test] fn ds4_empty_queue_is_not_invalid_device_or_bad_abi() {
    let no_reader=||Err(io::Error::from_raw_os_error(ERROR_NO_MORE_ITEMS as i32));
    assert_eq!(submitted(Kind::Ds4,no_reader()).unwrap(),Submission::WaitingForReader);
    assert_eq!(submitted(Kind::Xbox,no_reader()).unwrap(),Submission::WaitingForReader);
    for bad in [5,6,122,87,1167,1784] {assert!(submitted(Kind::Ds4,Err(io::Error::from_raw_os_error(bad))).is_err());}
    assert_eq!(submitted(Kind::Ds4,Ok(0)).unwrap(),Submission::Delivered);
    let b=ds4_report(1,&neutral_state(),10,0,0);
    assert_eq!(b.len(),71);assert_eq!(&b[8..17],&[128,128,128,128,8,0,0,0,0]);
}

#[cfg(test)]
#[test] fn windows_maps_wdf_empty_request_queue_to_the_only_retryable_error(){
    #[link(name="ntdll")]
    extern "system" {fn RtlNtStatusToDosError(status:i32)->u32;}
    // WdfIoQueueRetrieveNextRequest -> STATUS_NO_MORE_ENTRIES.
    let err=unsafe{RtlNtStatusToDosError(0x8000001au32 as i32)};
    assert_eq!(err,ERROR_NO_MORE_ITEMS);
    // Wrong ABI size (as in 0.4.4's 72-byte DS4_EX report) is NOT transient.
    let wrong_size=unsafe{RtlNtStatusToDosError(0xc0000206u32 as i32)};
    assert_ne!(wrong_size,ERROR_NO_MORE_ITEMS);
    assert!(submitted(Kind::Ds4,Err(io::Error::from_raw_os_error(wrong_size as i32))).is_err());
}
