#[path = "audio_haptics.rs"]
pub mod haptics;
use std::{
    mem::size_of,
    ptr::null_mut,
    thread,
    time::{Duration, Instant},
};
use windows_sys::{core::GUID, Win32::Media::Audio::*};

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
pub fn test_with_gain(speaker: bool, gain: u8) -> Result<(), String> {
    let ids = outputs();
    if ids.len() != 1 {
        return Err("Нужен один аудиовыход DualSense в Windows".into());
    }

    let fmt = WAVEFORMATEXTENSIBLE {
        Format: WAVEFORMATEX {
            wFormatTag: 0xfffe,
            nChannels: 4,
            nSamplesPerSec: 48000,
            nAvgBytesPerSec: 384000,
            nBlockAlign: 8,
            wBitsPerSample: 16,
            cbSize: 22,
        },
        Samples: WAVEFORMATEXTENSIBLE_0 {
            wValidBitsPerSample: 16,
        },
        dwChannelMask: 0x33,
        SubFormat: GUID::from_u128(0x00000001_0000_0010_8000_00aa00389b71),
    };
    let mut handle = null_mut();
    let mut data = samples(speaker);
    let scale=i32::from(gain.min(100));
    for v in &mut data { *v=(i32::from(*v)*scale/100) as i16; }
    let mut hdr = Box::new(WAVEHDR {
        lpData: data.as_mut_ptr().cast(),
        dwBufferLength: (data.len() * 2) as u32,
        ..Default::default()
    });
    let size = size_of::<WAVEHDR>() as u32;
    unsafe {
        // WAVEFORMATEXTENSIBLE includes 22 bytes after the common header.
        let code = waveOutOpen(&mut handle, ids[0], std::ptr::addr_of!(fmt.Format), 0, 0, 0);

        if code != 0 {
            return Err(format!("Недоступен 4-канальный звук DualSense · {code}"));
        }
        let prep = waveOutPrepareHeader(handle, &mut *hdr, size);
        if prep != 0 {
            waveOutClose(handle);
            return Err(format!("Ошибка подготовки аудио · {prep}"));
        }
        let write = waveOutWrite(handle, &mut *hdr, size);
        let deadline = Instant::now() + Duration::from_secs(3);
        let mut result = waveOutUnprepareHeader(handle, &mut *hdr, size);
        while result == 33 && Instant::now() < deadline {
            thread::sleep(Duration::from_millis(20));
            result = waveOutUnprepareHeader(handle, &mut *hdr, size);
        }
        let done = result == 0 && write == 0;
        if result != 0 {
            waveOutReset(handle);
            result = waveOutUnprepareHeader(handle, &mut *hdr, size);
        }
        if result != 0 {
            std::mem::forget(data);
            std::mem::forget(hdr);
            return Err("Устройство не освободило аудиобуфер".into());
        }
        waveOutClose(handle);
        if !done {
            return Err(format!("Аудиотест не завершён · {write}"));
        }
    }
    Ok(())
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
