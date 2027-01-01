use crate::protocol::Output;
use serde_json::{json, Value};
use std::time::Duration;

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum RgbMode {
    #[default]
    Solid,
    Cycle,
    Battery,
}
impl RgbMode {
    fn parse(v: Option<&Value>) -> Option<Self> {
        match v {
            None => Some(Self::Solid),
            Some(v) => match v.as_str()? {
                "solid" => Some(Self::Solid),
                "cycle" => Some(Self::Cycle),
                "battery" => Some(Self::Battery),
                _ => None,
            },
        }
    }
    fn name(self) -> &'static str {
        match self {
            Self::Solid => "solid",
            Self::Cycle => "cycle",
            Self::Battery => "battery",
        }
    }
}
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum PlayerMode {
    #[default]
    Mask,
    Battery,
}
impl PlayerMode {
    fn parse(v: Option<&Value>) -> Option<Self> {
        match v {
            None => Some(Self::Mask),
            Some(v) => match v.as_str()? {
                "mask" => Some(Self::Mask),
                "battery" => Some(Self::Battery),
                _ => None,
            },
        }
    }
    fn name(self) -> &'static str {
        match self {
            Self::Mask => "mask",
            Self::Battery => "battery",
        }
    }
}

/// None means leave that channel under the game's control, not turn it off.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Preferences {
    pub rgb: Option<[u8; 3]>,
    pub players: Option<u8>,
    pub rgb_mode: RgbMode,
    pub rgb_end: [u8; 3],
    pub period_ms: u32,
    pub player_mode: PlayerMode,
}
impl Default for Preferences {
    fn default() -> Self {
        Self {
            rgb: None,
            players: None,
            rgb_mode: RgbMode::Solid,
            rgb_end: [86, 160, 255],
            period_ms: 5000,
            player_mode: PlayerMode::Mask,
        }
    }
}
impl Preferences {
    pub fn parse(v: &Value) -> Option<Self> {
        let rgb = match v.get("rgb")? {
            Value::Null => None,
            c => Some(serde_json::from_value(c.clone()).ok()?),
        };
        let players = match v.get("players")? {
            Value::Null => None,
            m => Some(m.as_u64().filter(|&n| n <= 31)? as u8),
        };
        let rgb_end = match v.get("rgbEnd") {
            None => Self::default().rgb_end,
            Some(v) => serde_json::from_value(v.clone()).ok()?,
        };
        let period_ms = match v.get("periodMs") {
            None => Self::default().period_ms,
            Some(v) => v.as_u64().filter(|&n| (1500..=30000).contains(&n))? as u32,
        };
        Some(Self {
            rgb,
            players,
            rgb_mode: RgbMode::parse(v.get("rgbMode"))?,
            rgb_end,
            period_ms,
            player_mode: PlayerMode::parse(v.get("playerMode"))?,
        })
    }
    pub fn ui(self) -> Value {
        json!({"rgb":self.rgb,"players":self.players,"rgbMode":self.rgb_mode.name(),"rgbEnd":self.rgb_end,"periodMs":self.period_ms,"playerMode":self.player_mode.name()})
    }
}
fn blend(a: [u8; 3], b: [u8; 3], mix: f64) -> [u8; 3] {
    std::array::from_fn(|i| {
        (f64::from(a[i]) + (f64::from(b[i]) - f64::from(a[i])) * mix)
            .round()
            .clamp(0., 255.) as u8
    })
}
fn battery_rgb(level: u8) -> [u8; 3] {
    let level = f64::from(level.min(100));
    if level <= 50. {
        blend([225, 23, 18], [246, 161, 18], level / 50.)
    } else {
        blend([246, 161, 18], [23, 205, 70], (level - 50.) / 50.)
    }
}
fn battery_mask(level: u8) -> u8 {
    [0, 4, 10, 21, 27, 31][usize::from(level.min(100).div_ceil(20))]
}

/// Only send explicitly owned channels. Solid lights are written once per change/device;
/// dynamic lights are capped at 10 Hz (RGB) / 4 Hz (player battery), never fight a readback.
#[derive(Default)]
pub struct Lighting {
    desired: Preferences,
    attempted: Preferences,
    sent: Preferences,
    prepared_rgb: bool,
    errors: [Option<String>; 2],
    origin: Option<Duration>,
    last_rgb: Option<Duration>,
    last_players: Option<Duration>,
}
impl Lighting {
    pub fn desired(&self) -> Preferences {
        self.desired
    }
    pub fn sent(&self) -> Preferences {
        self.sent
    }
    pub fn error(&self) -> Option<&str> {
        self.errors.iter().find_map(|e| e.as_deref())
    }
    /// Explicit changes/retries only. Changing the player LEDs never re-claims RGB.
    pub fn set(&mut self, v: Preferences) {
        let rgb_changed = v.rgb != self.desired.rgb
            || v.rgb_mode != self.desired.rgb_mode
            || (v.rgb_mode == RgbMode::Cycle
                && (v.rgb_end != self.desired.rgb_end || v.period_ms != self.desired.period_ms));
        if rgb_changed || self.errors[0].is_some() {
            self.attempted.rgb = None;
            self.sent.rgb = None;
            self.errors[0] = None;
            self.origin = None;
            self.last_rgb = None;
            self.sent.rgb_mode = v.rgb_mode;
            self.sent.rgb_end = v.rgb_end;
            self.sent.period_ms = v.period_ms;
        }
        if v.players != self.desired.players
            || v.player_mode != self.desired.player_mode
            || self.errors[1].is_some()
        {
            self.attempted.players = None;
            self.sent.players = None;
            self.errors[1] = None;
            self.last_players = None;
            self.sent.player_mode = v.player_mode;
        }
        self.desired = v;
    }
    pub fn connection_changed(&mut self) {
        self.attempted = Preferences::default();
        self.sent = Preferences::default();
        self.prepared_rgb = false;
        self.errors = [None, None];
        self.origin = None;
        self.last_rgb = None;
        self.last_players = None;
    }
    pub fn pending(&self) -> bool {
        (self.desired.rgb.is_some() && self.attempted.rgb.is_none() && self.errors[0].is_none())
            || (self.desired.players.is_some()
                && self.attempted.players.is_none()
                && self.errors[1].is_none())
    }
    #[allow(dead_code)]
    pub fn apply_pending(&mut self, ready: bool, send: impl FnMut(Output) -> Result<(), String>) {
        self.apply_frame(ready, None, Duration::ZERO, send);
    }
    /// Pass a monotonic clock and the actual reported battery (None on basic BT/unknown).
    /// ready must exclude unavailable/competing owners; unknown battery never generates a fake value.
    pub fn apply_frame(
        &mut self,
        ready: bool,
        battery: Option<u8>,
        now: Duration,
        mut send: impl FnMut(Output) -> Result<(), String>,
    ) {
        if !ready {
            return;
        }
        let rgb = self
            .desired
            .rgb
            .and_then(|rgb| match self.desired.rgb_mode {
                RgbMode::Solid => Some(rgb),
                RgbMode::Battery => battery.map(battery_rgb),
                RgbMode::Cycle => {
                    let start = *self.origin.get_or_insert(now);
                    let elapsed = now.saturating_sub(start).as_millis();
                    let period = self.desired.period_ms.clamp(1500, 30000) as u128;
                    let phase = (elapsed % period) as f64 / period as f64;
                    let mix = 0.5 - 0.5 * (std::f64::consts::TAU * phase).cos();
                    Some(blend(rgb, self.desired.rgb_end, mix))
                }
            })
            .filter(|&rgb| {
                Some(rgb) != self.attempted.rgb
                    && self.errors[0].is_none()
                    && (self.desired.rgb_mode == RgbMode::Solid
                        || self
                            .last_rgb
                            .is_none_or(|t| now.saturating_sub(t) >= Duration::from_millis(100)))
            });
        let players = self
            .desired
            .players
            .and_then(|mask| match self.desired.player_mode {
                PlayerMode::Mask => Some(mask),
                PlayerMode::Battery => battery.map(battery_mask),
            })
            .filter(|&mask| {
                Some(mask) != self.attempted.players
                    && self.errors[1].is_none()
                    && (self.desired.player_mode == PlayerMode::Mask
                        || self
                            .last_players
                            .is_none_or(|t| now.saturating_sub(t) >= Duration::from_millis(250)))
            });
        if rgb.is_none() && players.is_none() {
            return;
        }
        if rgb.is_some() {
            self.attempted.rgb = rgb;
            self.last_rgb = Some(now);
        }
        if players.is_some() {
            self.attempted.players = players;
            self.last_players = Some(now);
        }
        let result = (|| {
            if rgb.is_some() && !self.prepared_rgb {
                send(Output {
                    release: true,
                    ..Default::default()
                })?;
                self.prepared_rgb = true;
            }
            send(Output {
                rgb,
                players,
                ..Default::default()
            })
        })();
        if rgb.is_some() {
            self.errors[0] = result.as_ref().err().cloned();
            if result.is_ok() {
                self.sent.rgb = rgb;
                self.sent.rgb_mode = self.desired.rgb_mode;
                self.sent.rgb_end = self.desired.rgb_end;
                self.sent.period_ms = self.desired.period_ms;
            }
        }
        if players.is_some() {
            self.errors[1] = result.as_ref().err().cloned();
            if result.is_ok() {
                self.sent.players = players;
                self.sent.player_mode = self.desired.player_mode;
            }
        }
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    const RED: [u8; 3] = [255, 0, 0];
    const BLUE: [u8; 3] = [0, 0, 255];
    fn tick(l: &mut Lighting, ready: bool, packets: &mut Vec<Output>) {
        l.apply_pending(ready, |p| {
            packets.push(p);
            Ok(())
        });
    }
    fn prefs(rgb: Option<[u8; 3]>, players: Option<u8>) -> Preferences {
        Preferences {
            rgb,
            players,
            ..Default::default()
        }
    }
    #[test]
    fn old_profile_is_not_implicit_ownership_and_new_config_round_trips() {
        assert!(
            Preferences::parse(&json!({"fx":[],"dead":10,"rgb":[203,150,250]})["lighting"])
                .is_none()
        );
        let lights = prefs(Some([0, 0, 0]), Some(0)); // Off is distinct from game mode.
        let saved = serde_json::from_str::<Value>(
            &json!({"lighting":lights.ui(),"rgb":[186,146,255]}).to_string(),
        )
        .unwrap();
        assert_eq!(Preferences::parse(&saved["lighting"]), Some(lights));
        assert_eq!(
            Preferences::parse(&json!({"rgb":null,"players":null})),
            Some(Preferences::default())
        );
        for bad in [
            json!({}),
            json!({"rgb":null,"players":32}),
            json!({"rgb":[256,0,0],"players":2}),
            json!({"rgb":[1,2],"players":null}),
            json!({"rgb":null,"players":-1}),
        ] {
            assert!(Preferences::parse(&bad).is_none());
        }
    }
    #[test]
    fn game_mode_never_claims_lighting_or_resets_leds() {
        let mut l = Lighting::default();
        let mut packets = Vec::new();
        for _ in 0..5 {
            l.connection_changed();
            tick(&mut l, false, &mut packets);
            for _ in 0..100 {
                tick(&mut l, true, &mut packets);
            }
        }
        assert!(packets.is_empty());
        l.set(prefs(Some(RED), Some(31)));
        tick(&mut l, true, &mut packets);
        assert_eq!(packets.len(), 2);
        packets.clear();
        l.set(Preferences::default());
        tick(&mut l, true, &mut packets);
        l.connection_changed();
        tick(&mut l, true, &mut packets);
        assert!(packets.is_empty());
        assert_eq!(l.sent(), Preferences::default());
    }
    #[test]
    fn startup_reconnect_and_same_values_do_not_flood() {
        let saved = prefs(Some(RED), Some(0));
        let mut l = Lighting::default();
        let mut packets = Vec::new();
        let ok = Preferences::parse(&saved.ui()).unwrap();
        l.set(ok);
        assert!(l.pending());
        tick(&mut l, false, &mut packets);
        assert!(packets.is_empty());
        // Every reconnection resets the controller's session; refresh once only.
        for _ in 0..3 {
            l.connection_changed();
            for _ in 0..100 {
                tick(&mut l, true, &mut packets);
            }
            assert_eq!(packets.len(), 2);
            assert!(packets[0].release);
            assert_eq!((packets[1].rgb, packets[1].players), (Some(RED), Some(0)));
            l.set(saved);
            tick(&mut l, true, &mut packets);
            assert_eq!(packets.len(), 2);
            assert_eq!(l.sent(), saved);
            assert!(!l.pending());
            packets.clear();
        }
    }
    #[test]
    fn each_channel_is_independent_and_hd_can_defer() {
        let mut l = Lighting::default();
        let mut packets = Vec::new();
        l.set(prefs(None, Some(31)));
        tick(&mut l, true, &mut packets);
        assert_eq!(packets.len(), 1);
        assert!(!packets[0].release);
        assert_eq!(packets[0].rgb, None);
        assert_eq!(packets[0].players, Some(31));
        packets.clear();
        l.set(prefs(Some(BLUE), Some(31)));
        tick(&mut l, false, &mut packets);
        assert!(packets.is_empty());
        tick(&mut l, true, &mut packets);
        assert_eq!(packets.len(), 2);
        assert!(packets[0].release);
        assert_eq!(packets[1].rgb, Some(BLUE));
        assert_eq!(packets[1].players, None);
        packets.clear();
        // Unchanged lights are not overwritten, even if a game has changed them.
        l.set(prefs(Some(BLUE), Some(4)));
        tick(&mut l, true, &mut packets);
        assert_eq!(packets.len(), 1);
        assert_eq!(packets[0].rgb, None);
        assert_eq!(packets[0].players, Some(4));
        packets.clear();
        l.set(prefs(Some(RED), None));
        tick(&mut l, true, &mut packets);
        assert_eq!(packets.len(), 1);
        assert!(!packets[0].release);
        assert_eq!(packets[0].rgb, Some(RED));
        assert_eq!(packets[0].players, None);
    }
    #[test]
    fn failed_writes_are_not_per_frame_retried() {
        let light = prefs(Some(BLUE), Some(2));
        let mut l = Lighting::default();
        l.set(light);
        let mut failures = 0;
        // A failed init aborts both pending settings until explicit retry/reconnect.
        l.apply_pending(true, |_| {
            failures += 1;
            Err("offline".into())
        });
        assert_eq!(l.sent(), Preferences::default());
        assert_eq!(l.error(), Some("offline"));
        for _ in 0..100 {
            l.apply_pending(true, |_| {
                failures += 1;
                Ok(())
            });
        }
        assert_eq!(failures, 1);
        l.set(light);
        let mut packets = Vec::new();
        tick(&mut l, true, &mut packets);
        assert_eq!(packets.len(), 2);
        assert_eq!(l.error(), None);
        // Retry only the failed changed channel, not an existing RGB claim.
        let next = prefs(Some(BLUE), Some(31));
        l.set(next);
        l.apply_pending(true, |_| {
            failures += 1;
            Err("write".into())
        });
        assert_eq!(l.sent(), prefs(Some(BLUE), None));
        l.set(next);
        packets.clear();
        tick(&mut l, true, &mut packets);
        assert_eq!(packets.len(), 1);
        assert_eq!(packets[0].players, Some(31));
        assert_eq!(packets[0].rgb, None);
        assert_eq!(l.error(), None);
    }
}

#[cfg(test)]
mod animation_tests {
    use super::*;
    fn t(ms: u64) -> Duration {
        Duration::from_millis(ms)
    }
    fn tick(l: &mut Lighting, ready: bool, battery: Option<u8>, ms: u64, p: &mut Vec<Output>) {
        l.apply_frame(ready, battery, t(ms), |out| {
            p.push(out);
            Ok(())
        });
    }
    #[test]
    fn cycle_respects_opt_in_clock_endpoints_rate_limit_and_game_release() {
        let mut l = Lighting::default();
        let mut p = Vec::new();
        let config = Preferences {
            rgb: Some([255, 0, 0]),
            rgb_mode: RgbMode::Cycle,
            rgb_end: [0, 0, 255],
            period_ms: 2000,
            ..Default::default()
        };
        assert_eq!(Preferences::parse(&config.ui()), Some(config));
        l.set(config);
        tick(&mut l, false, None, 0, &mut p);
        assert!(p.is_empty());
        tick(&mut l, true, None, 1, &mut p);
        assert_eq!(p.len(), 2);
        assert_eq!(p[1].rgb, config.rgb);
        assert!(p[0].release);
        for ms in 2..101 {
            tick(&mut l, true, None, ms, &mut p);
        }
        assert_eq!(p.len(), 2);
        tick(&mut l, true, None, 501, &mut p);
        assert_eq!(p.last().unwrap().rgb, Some([128, 0, 127]));
        tick(&mut l, true, None, 1001, &mut p);
        assert_eq!(p.last().unwrap().rgb, Some([0, 0, 255]));
        tick(&mut l, true, None, 2001, &mut p);
        assert_eq!(p.last().unwrap().rgb, config.rgb);
        assert!(p.iter().all(|x| x.players.is_none()));
        let n = p.len();
        l.set(Preferences {
            rgb: None,
            ..config
        });
        for ms in 2002..2300 {
            tick(&mut l, true, None, ms, &mut p);
        }
        assert_eq!(p.len(), n);
    }
    #[test]
    fn battery_leds_await_real_sample_quantize_and_do_not_claim_other_lights() {
        let mut l = Lighting::default();
        let mut p = Vec::new();
        l.set(Preferences {
            players: Some(31),
            player_mode: PlayerMode::Battery,
            rgb_mode: RgbMode::Battery,
            ..Default::default()
        });
        tick(&mut l, true, None, 0, &mut p);
        assert!(p.is_empty());
        assert!(l.pending());
        for (i, (b, mask)) in [(0, 0), (1, 4), (20, 4), (21, 10), (60, 21), (100, 31)]
            .into_iter()
            .enumerate()
        {
            tick(&mut l, true, Some(b), i as u64 * 300 + 300, &mut p);
            assert_eq!(p.last().unwrap().players, Some(mask));
        }
        assert_eq!(p.len(), 5);
        assert!(p.iter().all(|x| !x.release && x.rgb.is_none()));
        tick(&mut l, true, None, 2500, &mut p);
        assert_eq!(p.len(), 5);
        l.set(Preferences {
            rgb: Some([0; 3]),
            rgb_mode: RgbMode::Battery,
            ..Default::default()
        });
        tick(&mut l, true, None, 2600, &mut p);
        assert_eq!(p.len(), 5);
        tick(&mut l, true, Some(0), 2700, &mut p);
        assert_eq!(p.last().unwrap().rgb, Some(battery_rgb(0)));
        assert_eq!(p.last().unwrap().players, None);
        tick(&mut l, true, Some(100), 2900, &mut p);
        assert_eq!(p.last().unwrap().rgb, Some(battery_rgb(100)));
    }
    #[test]
    fn animation_failure_never_retries_every_frame() {
        let mut l = Lighting::default();
        let config = Preferences {
            rgb: Some([1, 2, 3]),
            rgb_mode: RgbMode::Cycle,
            ..Default::default()
        };
        l.set(config);
        let mut n = 0;
        for ms in 0..10000 {
            l.apply_frame(true, None, t(ms), |_| {
                n += 1;
                Err("write failed".into())
            });
        }
        assert_eq!(n, 1);
        assert_eq!(l.error(), Some("write failed"));
        l.set(config);
        let mut p = vec![];
        tick(&mut l, true, None, 10000, &mut p);
        assert_eq!(p.len(), 2);
        assert_eq!(l.error(), None);
    }
}
