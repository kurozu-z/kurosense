use crate::protocol::{Output, TouchContact};
use serde_json::{json, Value};
use std::time::Duration;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Preferences {
    pub mute_led: Option<u8>,
    pub speaker: Option<u8>,
    pub headset: Option<u8>,
    pub rumble_gain: u8,
    pub hd_gain: u8,
    pub touch_strength: Option<u8>,
}
impl Default for Preferences {
    fn default() -> Self {
        Self {
            mute_led: None,
            speaker: None,
            headset: None,
            rumble_gain: 100,
            hd_gain: 100,
            touch_strength: None,
        }
    }
}
impl Preferences {
    pub fn parse(v: &Value) -> Option<Self> {
        if !v.is_object() {
            return None;
        }
        let opt = |key: &str, max: u8| match v.get(key) {
            None | Some(Value::Null) => Some(None),
            Some(x) => x
                .as_u64()
                .filter(|&n| n <= u64::from(max))
                .map(|n| Some(n as u8)),
        };
        let gain = |key: &str| match v.get(key) {
            None => Some(100),
            Some(x) => x.as_u64().filter(|&n| n <= 100).map(|n| n as u8),
        };
        Some(Self {
            mute_led: opt("muteLed", 2)?,
            speaker: opt("speaker", 100)?,
            headset: opt("headset", 100)?,
            rumble_gain: gain("rumbleGain")?,
            hd_gain: gain("hdGain")?,
            touch_strength: opt("touchStrength", 100)?,
        })
    }
    pub fn ui(self) -> Value {
        json!({"muteLed":self.mute_led,"speaker":self.speaker,"headset":self.headset,
            "rumbleGain":self.rumble_gain,"hdGain":self.hd_gain,"touchStrength":self.touch_strength})
    }
}

/// Sony's documented speaker range is 0x3d..0x64 except zero = minimum/off.
pub fn speaker_raw(percent: u8) -> u8 {
    if percent == 0 {
        0
    } else {
        0x3d + ((u16::from(percent.min(100) - 1) * 39 + 49) / 99) as u8
    }
}
pub fn headset_raw(percent: u8) -> u8 {
    ((u16::from(percent.min(100)) * 127 + 50) / 100) as u8
}
pub fn scale_rumble(m: [u8; 2], gain: u8) -> [u8; 2] {
    m.map(|v| ((u16::from(v) * u16::from(gain.min(100)) + 50) / 100) as u8)
}

#[derive(Default)]
struct TouchPulse {
    previous: [Option<u8>; 2],
    queued: [Option<u8>; 2],
    last_start: Option<Duration>,
    stop_at: Option<Duration>,
}

/// Local overrides only. A successful write is a transport receipt, not hardware readback.
#[derive(Default)]
pub struct Feedback {
    desired: Preferences,
    attempted: Preferences,
    sent: Preferences,
    errors: [Option<String>; 4],
    pulse: TouchPulse,
}
impl Feedback {
    pub fn desired(&self) -> Preferences {
        self.desired
    }
    pub fn sent(&self) -> Preferences {
        self.sent
    }
    pub fn error(&self) -> Option<&str> {
        self.errors.iter().find_map(|e| e.as_deref())
    }
    pub fn pending(&self) -> bool {
        self.desired
            .mute_led
            .is_some_and(|n| Some(n) != self.attempted.mute_led)
            || self
                .desired
                .speaker
                .is_some_and(|n| Some(n) != self.attempted.speaker)
            || self
                .desired
                .headset
                .is_some_and(|n| Some(n) != self.attempted.headset)
    }
    pub fn set(&mut self, v: Preferences) {
        if self.desired.mute_led != v.mute_led || self.sent.mute_led != v.mute_led {
            self.attempted.mute_led = None;
            self.sent.mute_led = None;
            self.errors[0] = None;
        }
        if self.desired.speaker != v.speaker || self.sent.speaker != v.speaker {
            self.attempted.speaker = None;
            self.sent.speaker = None;
            self.errors[1] = None;
        }
        if self.desired.headset != v.headset || self.sent.headset != v.headset {
            self.attempted.headset = None;
            self.sent.headset = None;
            self.errors[2] = None;
        }
        if self.desired.touch_strength != v.touch_strength || self.errors[3].is_some() {
            self.pulse.queued = [None; 2];
            self.errors[3] = None;
        }
        self.sent.rumble_gain = v.rumble_gain;
        self.sent.hd_gain = v.hd_gain;
        self.sent.touch_strength = v.touch_strength;
        self.desired = v;
    }
    pub fn connection_changed(&mut self) {
        self.attempted = Preferences::default();
        self.sent = Preferences {
            rumble_gain: self.desired.rumble_gain,
            hd_gain: self.desired.hd_gain,
            touch_strength: self.desired.touch_strength,
            ..Default::default()
        };
        self.errors = [None, None, None, None];
        self.pulse = TouchPulse::default();
    }
    pub fn rumble(&self, m: [u8; 2]) -> [u8; 2] {
        scale_rumble(m, self.desired.rumble_gain)
    }
    pub fn hd_gain(&self) -> u8 {
        self.desired.hd_gain
    }
    /// Do not initialize routing; audio gains are appropriate only on a known audio-capable path.
    /// Other settings do not require controller audio.
    pub fn apply_pending(
        &mut self,
        ready: bool,
        audio_available: bool,
        mut send: impl FnMut(Output) -> Result<(), String>,
    ) {
        if !ready || !self.pending() {
            return;
        }
        let mute = self
            .desired
            .mute_led
            .filter(|&n| Some(n) != self.attempted.mute_led);
        let speaker = self
            .desired
            .speaker
            .filter(|&n| audio_available && Some(n) != self.attempted.speaker);
        let headset = self
            .desired
            .headset
            .filter(|&n| audio_available && Some(n) != self.attempted.headset);
        if mute.is_none() && speaker.is_none() && headset.is_none() {
            return;
        }
        if mute.is_some() {
            self.attempted.mute_led = mute;
        }
        if speaker.is_some() {
            self.attempted.speaker = speaker;
        }
        if headset.is_some() {
            self.attempted.headset = headset;
        }
        let result = send(Output {
            mute_led: mute,
            speaker_volume: speaker.map(speaker_raw),
            headphone_volume: headset.map(headset_raw),
            ..Default::default()
        });
        if mute.is_some() {
            self.errors[0] = result.as_ref().err().cloned();
            if result.is_ok() {
                self.sent.mute_led = mute;
            }
        }
        if speaker.is_some() {
            self.errors[1] = result.as_ref().err().cloned();
            if result.is_ok() {
                self.sent.speaker = speaker;
            }
        }
        if headset.is_some() {
            self.errors[2] = result.as_ref().err().cloned();
            if result.is_ok() {
                self.sent.headset = headset;
            }
        }
    }
    /// Call before granting the rumble path to another local effect, if a pulse is active.
    pub fn cancel_touch(
        &mut self,
        ready: bool,
        mut send: impl FnMut(Output) -> Result<(), String>,
    ) {
        self.pulse.queued = [None; 2];
        if self.pulse.stop_at.take().is_some() && ready {
            if let Err(e) = send(Output {
                rumble: Some([0; 2]),
                ..Default::default()
            }) {
                self.errors[3] = Some(e);
            }
        }
    }
    /// Small compatible-rumble pulse on a new touch contact, never a continuous effect.
    /// A caller must relinquish this path while native/app HD or game rumble owns it.
    pub fn touch_tick(
        &mut self,
        ready: bool,
        now: Duration,
        touches: [Option<TouchContact>; 2],
        mut send: impl FnMut(Output) -> Result<(), String>,
    ) {
        let contacts = touches.map(|t| t.map(|t| t.id));
        if !ready {
            self.pulse.previous = contacts;
            self.pulse.queued = [None; 2];
            self.pulse.stop_at = None;
            return;
        }
        if self.pulse.stop_at.is_some_and(|stop| now >= stop)
            || (self.pulse.stop_at.is_some()
                && (self.desired.touch_strength.unwrap_or(0) == 0 || self.desired.rumble_gain == 0))
        {
            self.pulse.stop_at = None;
            if let Err(e) = send(Output {
                rumble: Some([0; 2]),
                ..Default::default()
            }) {
                self.errors[3] = Some(e);
            }
        }
        let enabled = self.desired.touch_strength.unwrap_or(0) > 0
            && self.desired.rumble_gain > 0
            && self.errors[3].is_none();
        for id in &mut self.pulse.queued {
            if !contacts.contains(id) {
                *id = None;
            }
        }
        if enabled {
            for &id in contacts.iter().flatten() {
                if !self.pulse.previous.contains(&Some(id))
                    && !self.pulse.queued.contains(&Some(id))
                {
                    if let Some(slot) = self.pulse.queued.iter_mut().find(|q| q.is_none()) {
                        *slot = Some(id);
                    }
                }
            }
        } else {
            self.pulse.queued = [None; 2];
        }
        self.pulse.previous = contacts;
        if enabled
            && self.pulse.queued.iter().any(Option::is_some)
            && self.pulse.stop_at.is_none()
            && self
                .pulse
                .last_start
                .is_none_or(|last| now.saturating_sub(last) >= Duration::from_millis(120))
        {
            let strength = self.desired.touch_strength.unwrap_or(0);
            self.pulse.queued = [None; 2];
            self.pulse.last_start = Some(now);
            let motors = self.rumble(scale_rumble([94, 132], strength));
            if motors != [0; 2] {
                match send(Output {
                    rumble: Some(motors),
                    ..Default::default()
                }) {
                    Ok(()) => self.pulse.stop_at = Some(now + Duration::from_millis(40)),
                    Err(e) => self.errors[3] = Some(e),
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn t(ms: u64) -> Duration {
        Duration::from_millis(ms)
    }
    fn contact(id: u8) -> Option<TouchContact> {
        Some(TouchContact { id, x: 200, y: 400 })
    }
    #[test]
    fn parse_validate_and_gain_ranges() {
        assert_eq!(Preferences::parse(&json!({})), Some(Preferences::default()));
        let p = Preferences {
            mute_led: Some(2),
            speaker: Some(0),
            headset: Some(100),
            rumble_gain: 35,
            hd_gain: 50,
            touch_strength: Some(70),
        };
        assert_eq!(
            Preferences::parse(&serde_json::from_str(&p.ui().to_string()).unwrap()),
            Some(p)
        );
        for invalid in [
            json!(null),
            json!({"muteLed":3}),
            json!({"rumbleGain":101}),
            json!({"speaker":-1}),
            json!({"headset":0.4}),
            json!({"hdGain":null}),
        ] {
            assert!(Preferences::parse(&invalid).is_none());
        }
        assert_eq!(
            (speaker_raw(0), speaker_raw(1), speaker_raw(100)),
            (0, 61, 100)
        );
        assert_eq!((headset_raw(0), headset_raw(100)), (0, 127));
        assert_eq!(scale_rumble([255, 7], 0), [0, 0]);
        assert_eq!(scale_rumble([255, 7], 100), [255, 7]);
        assert_eq!(scale_rumble([255, 7], 50), [128, 4]);
    }
    fn apply(f: &mut Feedback, ready: bool, audio: bool, packets: &mut Vec<Output>) {
        f.apply_pending(ready, audio, |p| {
            packets.push(p);
            Ok(())
        });
    }
    #[test]
    fn no_implicit_ownership_independent_audio_gating_and_reconnect() {
        let mut f = Feedback::default();
        let mut packets = vec![];
        for _ in 0..50 {
            apply(&mut f, true, true, &mut packets);
        }
        assert!(packets.is_empty());
        let p = Preferences {
            mute_led: Some(1),
            speaker: Some(57),
            headset: Some(83),
            ..Default::default()
        };
        f.set(p);
        apply(&mut f, false, true, &mut packets);
        assert!(packets.is_empty());
        apply(&mut f, true, false, &mut packets);
        assert_eq!(packets.len(), 1);
        assert_eq!(packets[0].mute_led, Some(1));
        assert_eq!(packets[0].speaker_volume, None);
        assert_eq!(packets[0].headphone_volume, None);
        assert!(f.pending());
        for _ in 0..30 {
            apply(&mut f, true, false, &mut packets);
        }
        assert_eq!(packets.len(), 1);
        apply(&mut f, true, true, &mut packets);
        assert_eq!(packets.len(), 2);
        assert_eq!(packets[1].mute_led, None);
        assert_eq!(packets[1].speaker_volume, Some(speaker_raw(57)));
        assert_eq!(packets[1].headphone_volume, Some(headset_raw(83)));
        assert!(!f.pending());
        f.set(p);
        apply(&mut f, true, true, &mut packets);
        assert_eq!(packets.len(), 2);
        f.set(Preferences {
            speaker: Some(100),
            ..p
        });
        apply(&mut f, true, true, &mut packets);
        assert_eq!(packets.len(), 3);
        assert_eq!(packets[2].speaker_volume, Some(100));
        assert_eq!(packets[2].headphone_volume, None);
        assert_eq!(packets[2].mute_led, None);
        f.connection_changed();
        apply(&mut f, true, true, &mut packets);
        assert_eq!(packets.len(), 4);
        assert_eq!(packets[3].mute_led, Some(1));
        assert_eq!(packets[3].headphone_volume, Some(headset_raw(83)));
        f.set(Preferences::default());
        f.connection_changed();
        apply(&mut f, true, true, &mut packets);
        assert_eq!(packets.len(), 4);
    }
    fn touch(
        f: &mut Feedback,
        ready: bool,
        ms: u64,
        p: [Option<TouchContact>; 2],
        packets: &mut Vec<Output>,
    ) {
        f.touch_tick(ready, t(ms), p, |out| {
            packets.push(out);
            Ok(())
        });
    }
    #[test]
    fn two_fingers_independently_trigger_but_rate_limit_and_stop() {
        let mut f = Feedback::default();
        let mut packets = vec![];
        touch(&mut f, true, 0, [contact(1), None], &mut packets);
        assert!(packets.is_empty());
        f.set(Preferences {
            touch_strength: Some(100),
            rumble_gain: 50,
            ..Default::default()
        });
        touch(&mut f, true, 1, [None, None], &mut packets);
        touch(&mut f, true, 2, [contact(2), None], &mut packets);
        assert_eq!(packets.len(), 1);
        assert_eq!(packets[0].rumble, Some([47, 66]));
        touch(&mut f, true, 20, [contact(2), contact(3)], &mut packets);
        assert_eq!(packets.len(), 1);
        touch(&mut f, true, 42, [contact(3), contact(2)], &mut packets);
        assert_eq!(packets.len(), 2);
        assert_eq!(packets[1].rumble, Some([0, 0]));
        touch(&mut f, true, 122, [contact(3), contact(2)], &mut packets);
        assert_eq!(packets.len(), 3);
        assert_eq!(packets[2].rumble, Some([47, 66]));
        touch(&mut f, true, 162, [None, contact(2)], &mut packets);
        assert_eq!(packets.len(), 4);
        assert_eq!(packets[3].rumble, Some([0, 0]));
        for ms in 163..700 {
            touch(&mut f, true, ms, [contact(2), None], &mut packets);
        }
        assert_eq!(packets.len(), 4);
    }
    #[test]
    fn game_owner_blocks_touch_and_cancel_only_our_active_pulse() {
        let mut f = Feedback::default();
        f.set(Preferences {
            touch_strength: Some(80),
            ..Default::default()
        });
        let mut packets = vec![];
        touch(&mut f, false, 0, [contact(9), None], &mut packets);
        touch(&mut f, true, 1, [contact(9), None], &mut packets);
        assert!(packets.is_empty());
        touch(&mut f, true, 2, [None, None], &mut packets);
        touch(&mut f, true, 3, [contact(10), None], &mut packets);
        assert_eq!(packets.len(), 1);
        f.cancel_touch(true, |p| {
            packets.push(p);
            Ok(())
        });
        assert_eq!(packets.len(), 2);
        assert_eq!(packets[1].rumble, Some([0, 0]));
        f.cancel_touch(true, |p| {
            packets.push(p);
            Ok(())
        });
        touch(&mut f, false, 150, [contact(11), contact(12)], &mut packets);
        assert_eq!(packets.len(), 2);
        touch(&mut f, true, 200, [contact(11), contact(12)], &mut packets);
        assert_eq!(packets.len(), 2);
    }
    #[test]
    fn write_failures_wait_for_explicit_retry() {
        let mut f = Feedback::default();
        let p = Preferences {
            mute_led: Some(0),
            speaker: Some(5),
            ..Default::default()
        };
        f.set(p);
        let mut attempts = 0;
        for _ in 0..50 {
            f.apply_pending(true, true, |_| {
                attempts += 1;
                Err("closed".into())
            });
        }
        assert_eq!(attempts, 1);
        assert_eq!(f.error(), Some("closed"));
        f.set(p);
        let mut packets = vec![];
        apply(&mut f, true, true, &mut packets);
        assert_eq!(packets.len(), 1);
        assert_eq!(f.error(), None);
    }
}
