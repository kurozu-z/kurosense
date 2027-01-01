#[path = "audio_haptics.rs"]
pub mod haptics;
use std::mem::size_of;
use windows_sys::Win32::Media::Audio::*;

fn controller(w: &[u16]) -> bool {
    let name = String::from_utf16_lossy(w)
        .trim_end_matches('\0')
        .to_lowercase();
    if name.encode_utf16().count() == 31
        && (name.ends_with("dualsens") || name.ends_with("dualsen"))
    {
        return true;
    }
    [
        "dualsense",
        "wireless controll",
        "беспроводной конт",
        "wireless gamepad",
    ]
    .iter()
    .any(|x| name.contains(x))
}
fn outputs() -> Vec<u32> {
    unsafe {
        (0..waveOutGetNumDevs())
            .filter(|&i| {
                let mut c = WAVEOUTCAPSW::default();
                waveOutGetDevCapsW(i as usize, &mut c, size_of::<WAVEOUTCAPSW>() as u32) == 0
                    && controller(&{ c.szPname })
            })
            .collect()
    }
}
pub fn endpoints() -> (bool, bool) {
    let input = unsafe {
        (0..waveInGetNumDevs()).any(|i| {
            let mut c = WAVEINCAPSW::default();
            waveInGetDevCapsW(i as usize, &mut c, size_of::<WAVEINCAPSW>() as u32) == 0
                && controller(&{ c.szPname })
        })
    };
    (!outputs().is_empty(), input)
}
fn samples(speaker: bool) -> Vec<i16> {
    let mut out = vec![0; 48000 * 4];
    for (i, x) in out.chunks_exact_mut(4).enumerate() {
        let j = i % 24000;
        let t = j as f32 / 48000.;
        if speaker {
            if i < 8400 {
                let env = (1. - t / 0.175).powi(3);
                let n =
                    (2600. * env * (std::f32::consts::TAU * t * (820. - 1100. * t)).sin()) as i16;
                x[0] = n;
                x[1] = n;
            }
        } else if j < 16800 {
            let env = (t * std::f32::consts::PI / 0.35).sin().powi(2);
            x[2 + i / 24000] =
                (14000. * env * (std::f32::consts::TAU * t * (85. + 90. * t)).sin()) as i16;
        }
    }
    out
}
// Quadraphonic PCM. Never play the haptic channels through the default audio device.
pub fn test(speaker: bool) -> Result<(), String> {
    test_with_gain(speaker, 100)
}
extern "C" {
    fn ks_hd_pcm_probe(pcm: *const i16, frames: u32, speaker: i32, hid_path: *const u16) -> i32;
    fn ks_ha_stage() -> *const std::ffi::c_char;
}
/// Resolve the selected USB HID again when the user presses Test. Do not use a
/// substitute if the saved identity or the endpoint disappears during restart.
fn select_probe_pad(id: &str, mut pads: impl Iterator<Item=crate::io::Endpoint>) -> Result<crate::io::Endpoint,String> {
    let pad = pads.find(|p| !p.bt && p.id == id)
        .ok_or_else(|| "Selected USB controller is no longer present".to_owned())?;
    if pads.any(|p| !p.bt && p.id == id) {return Err("Ambiguous USB controller identity".into());}
    Ok(pad)
}
fn prepare_usb_hd(mut send:impl FnMut(&mut Vec<u8>)->Result<(),String>) -> Result<(),String> {
    // First stop both motors with valid bits set (even after a previous crash).
    // A separate neutral report leaves classic-emulation flags off for native
    // audio, as in SDL's PS5 effects path. It must never substitute for STOP.
    send(&mut crate::protocol::Output{rumble:Some([0;2]),..Default::default()}.packet(false,0))?;
    send(&mut crate::protocol::Output::default().packet(false,0))
}
pub fn test_selected(speaker: bool, gain: u8, id: &str) -> Result<(),String> {
    if gain == 0 {return Err("Test gain is zero; increase it and apply settings first".into());}
    let pad=select_probe_pad(id,crate::io::pads().into_iter().filter(|(_,bt)| !*bt)
        .filter_map(|(p,bt)|crate::io::Endpoint::discover(p,bt)))?;
    let hid=crate::io::Pad::verified(&pad)?;
    // Release the classic rumble latch left by the previous session. No
    // attach/detach, volume, trigger, or light commands; leave read-only HID alone.
    if !speaker && hid.writable {
        prepare_usb_hd(|packet|hid.send(packet))?;
    }
    run_probe(speaker,gain,Some(&pad.path))
}
pub fn test_with_gain(speaker: bool, gain: u8) -> Result<(), String> {
    run_probe(speaker,gain,None)
}
fn run_probe(speaker: bool, gain: u8, hid_path: Option<&str>) -> Result<(), String> {
    if gain == 0 {
        return Err("Test gain is zero; increase it and apply settings first".into());
    }
    let mut data=vec![0i16; 48_000]; // 250ms of quad silence while the verified route wakes
    data.extend(samples(speaker));
    let scale = i32::from(gain.min(100));
    for v in &mut data {
        *v = (i32::from(*v) * scale / 100) as i16;
    }
    // Drain the actuator/audio queue with 250 ms of explicit zero PCM.
    data.resize(data.len() + 48000, 0);
    let wide=hid_path.map(|p|p.encode_utf16().chain(Some(0)).collect::<Vec<_>>());
    let code = unsafe { ks_hd_pcm_probe(data.as_ptr(), (data.len()/4) as u32, i32::from(speaker), wide.as_ref().map_or(std::ptr::null(),|v|v.as_ptr())) };
    if code < 0 {
        let stage = unsafe { std::ffi::CStr::from_ptr(ks_ha_stage()) }.to_string_lossy();
        Err(format!("{stage} (WASAPI 0x{:08X})", code as u32))
    } else {
        Ok(())
    }
}
#[test]
fn route() {
    let a = samples(true);
    let b = samples(false);
    assert!(a.chunks_exact(4).all(|q| q[2] == 0 && q[3] == 0));
    assert!(b.chunks_exact(4).all(|q| q[0] == 0 && q[1] == 0));
    assert!(b[..96000].chunks_exact(4).all(|q| q[3] == 0));
    assert!(b[96000..].chunks_exact(4).all(|q| q[2] == 0));
    assert!(b.iter().any(|x| *x != 0));
}

#[test]
fn truncated_mic() {
    let name: Vec<_> = "Headset Microphone (2- DualSense Wireless Controller)"
        .encode_utf16()
        .take(31)
        .collect();
    assert!(controller(&name));
    assert!(!controller(
        &"Headset Microphone (USB)"
            .encode_utf16()
            .collect::<Vec<_>>()
    ));
}

#[test]
fn restarting_usb_probe_never_substitutes_another_device() {
    let ep=|id:&str,path:&str,bt:bool|crate::io::Endpoint{id:id.into(),path:path.into(),bt,stable:false,edge:false,virtual_usb:!bt};
    assert!(select_probe_pad("A",[ep("B","1",false)].into_iter()).is_err());
    assert!(select_probe_pad("A",[ep("A","bt",true)].into_iter()).is_err());
    assert!(select_probe_pad("A",[ep("A","1",false),ep("A","2",false)].into_iter()).is_err());
    let pad=select_probe_pad("A",[ep("A","bt",true),ep("A","vds",false),ep("B","2",false)].into_iter()).unwrap();
    assert_eq!(pad.path,"vds");
}
#[test]
fn usb_hd_requests_explicit_motor_stop_then_neutral_on_the_selected_path() {
    let mut writes=vec![];
    prepare_usb_hd(|b|{writes.push(b.clone());Ok(())}).unwrap();
    assert_eq!(writes.len(),2);
    assert_eq!(&writes[0][..5],&[2,3,0,0,0]);
    assert_eq!(writes[1],crate::protocol::Output::default().packet(false,0));
    let mut attempts=0;
    assert!(prepare_usb_hd(|_|{attempts+=1;Err("write failed".into())}).is_err());
    assert_eq!(attempts,1);
}

#[test]
fn selected_usb_parent_or_private_container_only() {
    use windows_sys::core::GUID;
    extern "C" { fn ks_probe_owner_match(s:*const u16,c:*const u16,a:*const GUID,b:*const GUID)->i32; }
    let a:Vec<u16>="USB_A".encode_utf16().chain(Some(0)).collect();
    let b:Vec<u16>="USB_B".encode_utf16().chain(Some(0)).collect();
    let none=[0u16];
    let id=GUID::from_u128(0xfeed_0001);
    let other=GUID::from_u128(0xfeed_0002);
    let shared=GUID::from_u128(0xffff_ffff_ffff_ffff);
    let zero=GUID::from_u128(0);
    let matches=|s:&[u16],c:&[u16],e:&GUID,f:&GUID| unsafe{ks_probe_owner_match(s.as_ptr(),c.as_ptr(),e,f)!=0};
    assert!(matches(&a,&a,&zero,&other));
    assert!(!matches(&a,&b,&id,&id));
    assert!(matches(&a,&none,&id,&id));
    assert!(!matches(&a,&none,&id,&other));
    assert!(!matches(&none,&a,&id,&id));
    assert!(!matches(&a,&none,&shared,&shared));
    assert!(!matches(&a,&none,&zero,&zero));
}
