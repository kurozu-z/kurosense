use serde_json::{json, Value};
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TouchContact {
    pub id: u8,
    pub x: u16,
    pub y: u16,
}

impl TouchContact {
    // HID common input format: 7-bit contact ID, inactive flag, packed 12-bit X/Y.
    // Reference: Sony's Linux driver, drivers/hid/hid-playstation.c.
    fn decode(p: &[u8; 4]) -> Option<Self> {
        if p[0] & 0x80 != 0 {
            return None;
        }
        let x = u16::from(p[1]) | (u16::from(p[2] & 0x0f) << 8);
        let y = u16::from(p[2] >> 4) | (u16::from(p[3]) << 4);
        // Ignore corrupt contacts, rather than drawing them on the edge of the pad.
        if x >= 1920 || y >= 1080 {
            return None;
        }
        Some(Self {
            id: p[0] & 0x7f,
            x,
            y,
        })
    }

    fn ui(self) -> Value {
        json!({"id": self.id, "x": self.x, "y": self.y})
    }
}
#[derive(Default, Debug, Clone, Copy)]
pub struct State {
    pub axes: [u8; 4],
    pub triggers: [u8; 2],
    pub keys: [u8; 3],
    pub battery: Option<u8>,
    pub charging: bool,
    pub gyro: [i16; 3],
    pub accel: [i16; 3],
    pub touch: Option<[u16; 2]>,
    pub touches: [Option<TouchContact>; 2],
}
pub fn crc(seed: u8, data: &[u8]) -> u32 {
    let mut h = crc32fast::Hasher::new();
    h.update(&[seed]);
    h.update(data);
    h.finalize()
}
pub fn decode(b: &[u8], bt: bool) -> Option<State> {
    let mut s = State::default();
    if b.len() < 10 {
        return None;
    }
    if bt && b[0] == 1 {
        s.axes.copy_from_slice(&b[1..5]);
        s.keys.copy_from_slice(&b[5..8]);
        s.triggers.copy_from_slice(&b[8..10]);
        return Some(s);
    }
    let p = match b[0] {
        49 if bt && b.len() >= 78 => {
            if crc(0xa1, &b[..74]).to_le_bytes() != b[74..78] {
                return None;
            }
            &b[2..]
        }
        1 if !bt && b.len() >= 64 => &b[1..],
        _ => return None,
    };
    s.axes.copy_from_slice(&p[..4]);
    s.triggers.copy_from_slice(&p[4..6]);
    s.keys.copy_from_slice(&p[7..10]);
    let val = |i: usize| i16::from_le_bytes([p[i], p[i + 1]]);
    for i in 0..3 {
        s.gyro[i] = val(15 + i * 2);
        s.accel[i] = val(21 + i * 2)
    }
    let status = p[52] >> 4;
    s.charging = status == 1;
    if status <= 2 {
        s.battery = Some(if status == 2 {
            100
        } else {
            ((p[52] & 15) * 10 + 5).min(100)
        })
    }
    // USB and full Bluetooth have the same two consecutive contact records.
    // Basic Bluetooth returns earlier, leaving both slots empty.
    for (slot, bytes) in s.touches.iter_mut().zip(p[32..40].chunks_exact(4)) {
        *slot = TouchContact::decode(bytes.try_into().unwrap());
    }
    // Legacy consumers still see the first currently active contact.
    s.touch = s.touches.iter().flatten().next().map(|t| [t.x, t.y]);
    Some(s)
}
impl State {
    pub fn ui(&self) -> Value {
        json!({"axes":self.axes,"lt":self.triggers[0],"rt":self.triggers[1],"keys":self.keys,"battery":self.battery,"charging":self.charging,"gyro":self.gyro,"accel":self.accel,"touch":self.touch,"touches":self.touches.map(|t| t.map(TouchContact::ui))})
    }
    pub fn xbox(&self, dead: u8) -> [u8; 12] {
        let [a, b, c] = self.keys;
        let mut flags: u16 = [1, 9, 8, 10, 2, 6, 4, 5, 0, 0, 0, 0, 0, 0, 0, 0][(a & 15) as usize];
        for (v, mask, flag) in [
            (a, 16, 0x4000),
            (a, 32, 0x1000),
            (a, 64, 0x2000),
            (a, 128, 0x8000),
            (b, 1, 0x100),
            (b, 2, 0x200),
            (b, 16, 32),
            (b, 32, 16),
            (b, 64, 64),
            (b, 128, 128),
            (c, 1, 1024),
        ] {
            if v & mask != 0 {
                flags |= flag
            }
        }
        let mut r = [0; 12];
        r[..2].copy_from_slice(&flags.to_le_bytes());
        r[2..4].copy_from_slice(&self.triggers);
        for (i, &x) in self.axes.iter().enumerate() {
            let v = x as i32 - 128;
            let span = if v < 0 { 128 } else { 127 };
            let d = dead.min(60) as i32;
            let n = (v.abs() - d).max(0) * 32767 / (span - d)
                * v.signum()
                * if i % 2 == 1 { -1 } else { 1 };
            r[4 + i * 2..6 + i * 2].copy_from_slice(&(n as i16).to_le_bytes())
        }
        r
    }
}
#[derive(Clone, Copy, Default)]
pub struct Effect {
    pub kind: u8,
    pub start: u8,
    pub force: u8,
    pub hz: u8,
}
impl Effect {
    pub fn encode(self) -> [u8; 11] {
        let mut r = [0u8; 11];
        let start = self.start.min(9);
        let force = self.force.clamp(1, 8) - 1;
        match self.kind {
            1 | 3 => {
                r[0] = if self.kind == 1 { 0x21 } else { 0x26 };
                let mut bits = 0u32;
                let mask = 0x3ffu16 & (!0u16 << start);
                r[1..3].copy_from_slice(&mask.to_le_bytes());
                for i in start..10 {
                    bits |= (force as u32) << (3 * i)
                }
                r[3..7].copy_from_slice(&bits.to_le_bytes());
                if self.kind == 3 {
                    r[9] = self.hz.clamp(1, 80)
                }
            }
            2 => {
                r[0] = 0x25;
                let a = start.clamp(2, 7);
                let m: u16 = (1 << a) | (1 << (a + 2));
                r[1..3].copy_from_slice(&m.to_le_bytes());
                r[3] = force
            }
            _ => r[0] = 5,
        }
        r
    }
}
#[derive(Default, Clone, Copy)]
pub struct Output {
    pub fx: Option<[Effect; 2]>,
    pub rumble: Option<[u8; 2]>,
    pub rgb: Option<[u8; 3]>,
    pub players: Option<u8>,
    pub mute_led: Option<u8>,
    pub speaker_volume: Option<u8>,
    pub headphone_volume: Option<u8>,
    pub release: bool,
}
impl Output {
    pub fn packet(&self, bt: bool, seq: u8) -> Vec<u8> {
        let mut b = vec![0; if bt { 78 } else { 48 }];
        let p = if bt {
            b[..3].copy_from_slice(&[49, seq << 4, 16]);
            &mut b[3..]
        } else {
            b[0] = 2;
            &mut b[1..]
        };
        if let Some([l, r]) = self.fx {
            p[0] |= 12;
            p[10..21].copy_from_slice(&r.encode());
            p[21..32].copy_from_slice(&l.encode())
        }
        if let Some([big, small]) = self.rumble {
            p[0] |= 3;
            p[2] = small;
            p[3] = big
        }
        // HID volume-only bits leave audio path, microphone and haptics untouched.
        // Sony Linux driver and XInput_HID DualSense SetStateData layout.
        if let Some(volume) = self.headphone_volume {
            p[0] |= 0x10;
            p[4] = volume.min(0x7f);
        }
        if let Some(volume) = self.speaker_volume {
            p[0] |= 0x20;
            p[5] = if volume == 0 {
                0
            } else {
                volume.clamp(0x3d, 0x64)
            };
        }
        // The orange LED is independent of actual microphone mute (bit 1 of p[1]).
        if let Some(mode) = self.mute_led {
            p[1] |= 0x01;
            p[8] = mode.min(2);
        }
        if self.release {
            p[38] |= 2;
            p[41] = 2
        }
        if let Some(rgb) = self.rgb {
            p[1] |= 4;
            p[44..47].copy_from_slice(&rgb)
        }
        // Sony hid-playstation.c: player indicator enable bit and five white LEDs.
        if let Some(players) = self.players {
            p[1] |= 0x10;
            p[43] = players & 0x1f;
        }
        if bt {
            let check = crc(0xa2, &b[..74]);
            b[74..].copy_from_slice(&check.to_le_bytes())
        }
        b
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn usb() {
        let mut b = [0; 64];
        b[0] = 1;
        b[1..5].fill(128);
        b[8] = 0x28;
        b[53] = 0x17;
        b[33] = 128;
        b[37] = 128;
        let s = decode(&b, false).unwrap();
        assert_eq!(s.battery, Some(75));
        assert!(s.charging);
        assert_eq!(s.xbox(10), [0, 16, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0]);
        assert!(s.touch.is_none())
    }
    #[test]
    fn check_bt() {
        let mut b = [0; 78];
        b[0] = 49;
        b[6] = 180;
        let check = crc(0xa1, &b[..74]);
        b[74..].copy_from_slice(&check.to_le_bytes());
        assert_eq!(decode(&b, true).unwrap().triggers[0], 180);
        b[4] = 1;
        assert!(decode(&b, true).is_none())
    }
    #[test]
    fn simple() {
        assert_eq!(
            decode(&[1, 5, 6, 7, 8, 0x28, 0, 0, 12, 255], true)
                .unwrap()
                .triggers,
            [12, 255]
        );
        assert!(decode(&[0; 9], true).is_none())
    }
    // Literal bytes correspond to slot 0 (id 4, x=0x456, y=0x321)
    // and slot 1 (id 127, x=1919, y=1079) in a USB report.
    fn touch_report() -> [u8; 64] {
        let mut b = [0; 64];
        b[0] = 1;
        b[33..41].copy_from_slice(&[4, 0x56, 0x14, 0x32, 127, 0x7f, 0x77, 0x43]);
        b
    }
    fn as_bt(usb: &[u8; 64]) -> [u8; 78] {
        let mut b = [0; 78];
        b[0] = 49;
        b[1] = 0x10;
        b[2..65].copy_from_slice(&usb[1..]);
        let checksum = crc(0xa1, &b[..74]);
        b[74..].copy_from_slice(&checksum.to_le_bytes());
        b
    }
    #[test]
    fn touch_both_contacts_usb_and_bt() {
        let b = touch_report();
        let usb = decode(&b, false).unwrap();
        let bt = decode(&as_bt(&b), true).unwrap();
        let expected = json!([{"id":4,"x":1110,"y":801},{"id":127,"x":1919,"y":1079}]);
        for s in [usb, bt] {
            assert_eq!(s.ui()["touches"], expected);
            assert_eq!(s.ui()["touch"], json!([1110, 801]));
        }
    }
    #[test]
    fn touch_first_second_and_lifts() {
        for bt in [false, true] {
            let mut b = touch_report();
            let read = |x: &[u8; 64]| {
                if bt {
                    decode(&as_bt(x), true)
                } else {
                    decode(x, false)
                }
            };
            let a = json!({"id":4,"x":1110,"y":801});
            let z = json!({"id":127,"x":1919,"y":1079});
            b[37] |= 0x80; // Old coordinates in the lifted slot must not be emitted.
            assert_eq!(read(&b).unwrap().ui()["touches"], json!([a, null]));
            b[33] |= 0x80;
            b[37] &= 0x7f;
            let s = read(&b).unwrap();
            assert_eq!(s.ui()["touches"], json!([null, z]));
            assert_eq!(s.ui()["touch"], json!([1919, 1079]));
            b[37] |= 0x80;
            let s = read(&b).unwrap();
            assert_eq!(s.ui()["touches"], json!([null, null]));
            assert!(s.ui()["touch"].is_null());
        }
    }
    #[test]
    fn touch_edges_and_invalid_coordinates() {
        let mut b = touch_report();
        // Exactly zero and the last addressable pixel are legitimate.
        b[33..37].fill(0);
        assert_eq!(
            decode(&b, false).unwrap().ui()["touches"],
            json!([
                {"id":0,"x":0,"y":0},{"id":127,"x":1919,"y":1079}
            ])
        );
        // x=1920 is just past the physical width; discard only that contact.
        b[34..37].copy_from_slice(&[0x80, 0x07, 0]);
        assert_eq!(
            decode(&b, false).unwrap().ui()["touches"],
            json!([
                null,{"id":127,"x":1919,"y":1079}
            ])
        );
        // y=1080 is just past the height, and 0xfff cannot become an edge marker.
        b[38..41].copy_from_slice(&[0xff, 0x8f, 0x43]);
        assert_eq!(
            decode(&b, false).unwrap().ui()["touches"],
            json!([null, null])
        );
        b[33..37].copy_from_slice(&[12, 0, 0x80, 0x43]);
        assert_eq!(
            decode(&b, false).unwrap().ui()["touches"],
            json!([null, null])
        );
    }
    #[test]
    fn touch_basic_bt_short_bad_crc_and_wrong_transport() {
        let b = touch_report();
        let bt = as_bt(&b);
        let basic = [1, 5, 6, 7, 8, 0x28, 0, 0, 12, 255];
        let s = decode(&basic, true).unwrap();
        assert_eq!(s.ui()["touches"], json!([null, null]));
        assert!(s.ui()["touch"].is_null());
        let mut bad_crc = bt;
        bad_crc[38] ^= 0x80;
        assert!(decode(&bad_crc, true).is_none());
        assert!(decode(&b[..63], false).is_none());
        assert!(decode(&bt[..77], true).is_none());
        assert!(decode(&bt, false).is_none());
        assert!(decode(&basic[..9], true).is_none());
    }
    #[test]
    fn touch_contact_identity_is_preserved() {
        let mut b = touch_report();
        // A new contact after ID wraps to zero is still active and independent.
        b[37] = 0;
        b[33] = 110;
        assert_eq!(
            decode(&b, false).unwrap().ui()["touches"],
            json!([
                {"id":110,"x":1110,"y":801}, {"id":0,"x":1919,"y":1079}
            ])
        );
        // Hardware can report an unchanged contact in a different slot; retain its ID.
        b[33..41].copy_from_slice(&[0, 0x7f, 0x77, 0x43, 110, 0x56, 0x14, 0x32]);
        assert_eq!(
            decode(&b, false).unwrap().ui()["touches"],
            json!([
                {"id":0,"x":1919,"y":1079}, {"id":110,"x":1110,"y":801}
            ])
        );
    }
    #[test]
    fn lighting_packets_are_independent_and_crc_correct() {
        for bt in [false, true] {
            let offset = if bt { 3 } else { 1 };
            for mask in [
                None,
                Some(0),
                Some(4),
                Some(10),
                Some(21),
                Some(27),
                Some(31),
            ] {
                for rgb in [None, Some([0, 0, 0]), Some([7, 44, 99])] {
                    let b = Output {
                        rgb,
                        players: mask,
                        ..Default::default()
                    }
                    .packet(bt, 3);
                    assert_eq!(b[offset], 0); // No audio, rumble, or trigger updates.
                    assert_eq!(
                        b[offset + 1],
                        (if rgb.is_some() { 4 } else { 0 }) | (if mask.is_some() { 16 } else { 0 })
                    );
                    assert!(b[offset + 2..offset + 43].iter().all(|&v| v == 0));
                    assert_eq!(b[offset + 43], mask.unwrap_or(0));
                    assert_eq!(&b[offset + 44..offset + 47], &rgb.unwrap_or_default());
                    if bt {
                        assert_eq!(&b[..3], &[49, 48, 16]);
                        assert_eq!(&b[74..], &crc(0xa2, &b[..74]).to_le_bytes());
                    } else {
                        assert_eq!(b[0], 2);
                    }
                }
            }
            // High bits cannot be sent as undocumented control flags.
            let b = Output {
                players: Some(0xff),
                ..Default::default()
            }
            .packet(bt, 0);
            assert_eq!(b[offset + 43], 31);
            // An explicit RGB setup packet never updates player lights.
            let b = Output {
                release: true,
                ..Default::default()
            }
            .packet(bt, 0);
            assert_eq!(b[offset], 0);
            assert_eq!(b[offset + 1], 0);
            assert_eq!(b[offset + 38], 2);
            assert_eq!(b[offset + 41], 2);
            assert_eq!(b[offset + 43], 0);
            if bt {
                assert_eq!(&b[74..], &crc(0xa2, &b[..74]).to_le_bytes());
            }
        }
    }
    #[test]
    fn framing() {
        let out = Output {
            fx: Some([
                Effect {
                    kind: 1,
                    start: 2,
                    force: 8,
                    hz: 0,
                },
                Effect::default(),
            ]),
            ..Default::default()
        };
        let b = out.packet(true, 15);
        assert_eq!(&b[..4], &[49, 240, 16, 12]);
        assert_eq!(b[13], 5);
        assert_eq!(&b[24..27], &[33, 252, 3]);
        assert_eq!(b.len(), 78);
        assert_eq!(out.packet(false, 0).len(), 48)
    }
    #[test]
    fn axes() {
        let s = State {
            axes: [0, 255, 127, 0],
            keys: [1, 0, 0],
            ..Default::default()
        };
        assert_eq!(s.xbox(10), [9, 0, 0, 0, 1, 128, 1, 128, 0, 0, 255, 127])
    }
}
pub fn hd_frame(seq: u8, index: u8) -> Vec<u8> {
    hd_frame_with_gain(seq, index, 100)
}
/// Attenuates only the existing local stereo HD test samples.
pub fn hd_frame_with_gain(seq: u8, index: u8, gain: u8) -> Vec<u8> {
    hd_probe_packet(seq, index, Some(index), gain)
}
/// Report payload verified against independent DualSense BT 0x32 implementations.
/// The sample index is separate from the per-stream counter so prime/drain
/// silence still advances the counter. The control block has four reserved
/// bytes, then a 64-ms-class buffer for resilience, then the stream counter.
pub fn hd_probe_packet(seq: u8, counter: u8, index: Option<u8>, gain: u8) -> Vec<u8> {
    let mut b = vec![0u8; 142];
    b[0] = 0x32;
    b[1] = (seq & 15) << 4;
    b[2..13].copy_from_slice(&[0x91, 7, 0xfe, 0, 0, 0, 0, 0x40, counter, 0x92, 0x40]);
    if let Some(index) = index.filter(|i| *i < 80) {
        let local = index % 40;
        if local < 34 {
            for j in 0..32 {
                let t = (local as usize * 32 + j) as f32 / 3000.;
                let wave = (t * std::f32::consts::TAU * (96. + 100. * t)).sin();
                let env = (t * std::f32::consts::PI / 0.363).sin().max(0.);
                let sample = (wave * env * 78.) as i8 as i16;
                let scaled = sample.signum() * ((sample.abs() * gain.min(100) as i16 + 50) / 100);
                b[13 + 2 * j + (index / 40).min(1) as usize] = scaled as i8 as u8;
            }
        }
    }
    let sum = crc(0xa2, &b[..138]);
    b[138..].copy_from_slice(&sum.to_le_bytes());
    b
}
#[test]
fn stereo() {
    let a = hd_frame(1, 15);
    assert_eq!(
        &a[..13],
        &[0x32, 0x10, 0x91, 7, 0xfe, 0, 0, 0, 0, 0x40, 15, 0x92, 0x40]
    );
    let b = hd_frame(1, 55);
    assert!(a[13..77].chunks_exact(2).all(|x| x[1] == 0));
    assert!(b[13..77].chunks_exact(2).all(|x| x[0] == 0));
    assert!(a[13..77].iter().any(|&x| x != 0));
    assert_eq!(crc(0xa2, &a[..138]).to_le_bytes(), a[138..]);
}

#[test]
fn volume_and_mute_packets_only_touch_selected_flags() {
    for bt in [false, true] {
        let o = if bt { 3 } else { 1 };
        for (headset, speaker, led) in [
            (None, None, Some(2)),
            (Some(55), None, None),
            (None, Some(85), None),
            (Some(127), Some(100), Some(0)),
        ] {
            let b = Output {
                headphone_volume: headset,
                speaker_volume: speaker,
                mute_led: led,
                ..Default::default()
            }
            .packet(bt, 2);
            assert_eq!(
                b[o],
                if headset.is_some() { 16 } else { 0 } | if speaker.is_some() { 32 } else { 0 }
            );
            assert_eq!(b[o + 1], if led.is_some() { 1 } else { 0 });
            assert_eq!(b[o + 4], headset.unwrap_or(0));
            assert_eq!(b[o + 5], speaker.unwrap_or(0));
            assert_eq!(b[o + 8], led.unwrap_or(0));
            // No routing changes, mic mute, rumble, triggers or lightbar flags/payload.
            for i in 0..47 {
                if ![0, 1, 4, 5, 8].contains(&i) {
                    assert_eq!(b[o + i], 0);
                }
            }
            if bt {
                assert_eq!(b[74..], crc(0xa2, &b[..74]).to_le_bytes());
            }
        }
        let b = Output {
            headphone_volume: Some(250),
            speaker_volume: Some(1),
            mute_led: Some(10),
            ..Default::default()
        }
        .packet(bt, 0);
        assert_eq!((b[o + 4], b[o + 5], b[o + 8]), (127, 61, 2));
    }
}
#[test]
fn hd_gain_scales_signed_samples_leaving_framing_crc_and_stereo() {
    for index in [8, 15, 30, 55, 70] {
        let full = hd_frame(3, index);
        let zero = hd_frame_with_gain(3, index, 0);
        let half = hd_frame_with_gain(3, index, 50);
        assert_eq!(full, hd_frame_with_gain(3, index, 100));
        assert_eq!(zero[..13], full[..13]);
        assert_eq!(half[..13], full[..13]);
        assert!(zero[13..138].iter().all(|&v| v == 0));
        for (&a, &h) in full[13..138].iter().zip(&half[13..138]) {
            let signed = a as i8 as i16;
            let h = h as i8 as i16;
            assert_eq!(h, signed.signum() * ((signed.abs() + 1) / 2));
        }
        for b in [zero, half, full] {
            assert_eq!(b[138..], crc(0xa2, &b[..138]).to_le_bytes());
        }
    }
}
