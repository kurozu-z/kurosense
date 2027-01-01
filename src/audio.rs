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
    fn ks_hd_pcm_probe(pcm: *const i16, frames: u32, speaker: i32) -> i32;
    fn ks_ha_stage() -> *const std::ffi::c_char;
}
pub fn test_with_gain(speaker: bool, gain: u8) -> Result<(), String> {
    if gain == 0 {
        return Err("Test gain is zero; increase it and apply settings first".into());
    }
    let mut data = samples(speaker);
    let scale = i32::from(gain.min(100));
    for v in &mut data {
        *v = (i32::from(*v) * scale / 100) as i16;
    }
    // Drain the actuator/audio queue with 250 ms of explicit zero PCM.
    data.resize(data.len() + 48000, 0);
    let code =
        unsafe { ks_hd_pcm_probe(data.as_ptr(), (data.len() / 4) as u32, i32::from(speaker)) };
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
