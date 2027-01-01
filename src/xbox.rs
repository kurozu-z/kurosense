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
        bus.transfer(&ev, &mut message::<8>(1), true, ctl(2), 300)?;
        for id in 1..=16 {
            let mut plugin = kind.plug(id);
            if bus.transfer(&ev, &mut plugin, true, ctl(0), 300).is_ok() {
                let pad = Self {
                    kind, started: std::time::Instant::now(), counter:0, bus,
                    ev,
                    id,
                    notify,
                };
                pad.bus
                    .transfer(&pad.ev, &mut message::<8>(id), true, ctl(3), 3500)?;
                return Ok(pad);
            }
        }
        Err(io::Error::other("ViGEmBus не создал контроллер"))
    }
    pub fn state(&mut self, state: &crate::protocol::State, dead:u8) -> io::Result<Option<[u8;2]>> {
        if self.kind == Kind::Xbox { return self.update(state.xbox(dead)); }
        let ticks=(self.started.elapsed().as_micros()*3/16) as u16;
        let mut b=ds4_report(self.id, state, dead, self.counter, ticks);
        self.counter=self.counter.wrapping_add(1);
        self.bus.transfer(&self.ev,&mut b,true,ctl(0x202),100)?;
        self.notification()
    }
    pub fn neutral(&mut self) -> io::Result<()> {
        self.state(&crate::protocol::State{axes:[128;4],keys:[8,0,0],..Default::default()},0).map(|_|())
    }
    pub fn update(&mut self, report: [u8; 12]) -> io::Result<Option<[u8; 2]>> {
        let mut buf = message::<20>(self.id);
        buf[8..].copy_from_slice(&report);
        self.bus
            .transfer(&self.ev, &mut buf, true, ctl(0x201), 100)?;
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

// DS4_REPORT_EX: packed 63-byte payload, inside a 4-byte aligned (72-byte) request.
fn ds4_report(id:u32,s:&crate::protocol::State,dead:u8,n:u8,ticks:u16)->[u8;72] {
    let mut b=message::<72>(id);
    let r=&mut b[8..71];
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
    let b=ds4_report(4,&s,10,1,0x1234);assert_eq!(&b[..8],&[72,0,0,0,4,0,0,0]);
    assert_eq!(&b[8..19],&[0,128,255,128,0xa8,0x91,7,80,130,0x34,0x12]);
    assert_eq!(b[42],128);assert_eq!(b[46],128);
    assert_eq!(&Kind::Ds4.plug(5)[8..],&[2,0,0,0,0x4c,5,0xc4,5]);
    assert_ne!(Kind::Ds4.plug(5),Kind::Xbox.plug(5));
}
