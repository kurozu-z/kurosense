//! Explicit, local Bluetooth tactile probe. No game sound capture.
use crate::protocol;
use serde_json::{json, Value};
use std::time::{Duration, Instant};

// The controller plays 32 stereo frames at 3 kHz per 0x32 report. Burst
// catch-up sends must not substitute for this cadence.
pub const PERIOD: Duration = Duration::from_micros(10_667);
pub const PRIME: u16 = 8;
const INIT_PULSE: Duration = Duration::from_millis(40);
const INIT_REPORTS: u8 = 3;
pub const EFFECT: u16 = 80;
pub const DRAIN: u16 = 28;
pub const TOTAL: u16 = PRIME + EFFECT + DRAIN;
#[derive(Default)]
pub struct Test {
    run: Option<Run>,
    sent: u16,
    error: Option<String>,
    late: u16,
    timer: Option<TimerPeriod>,
}
#[link(name = "winmm")]
extern "system" {
    fn timeBeginPeriod(period: u32) -> u32;
    fn timeEndPeriod(period: u32) -> u32;
}
struct TimerPeriod;
impl TimerPeriod {
    fn high_resolution() -> Option<Self> {
        (unsafe { timeBeginPeriod(1) } == 0).then_some(Self)
    }
}
impl Drop for TimerPeriod {
    fn drop(&mut self) {
        unsafe {
            timeEndPeriod(1);
        }
    }
}
struct Run {
    next: Instant,
    expires: Instant,
    gain: u8,
    setup: u8,
    setup_motors: [u8; 2],
}
impl Test {
    pub fn active(&self) -> bool {
        self.run.is_some()
    }
    pub fn state(&self) -> Value {
        json!({"running":self.active(),"sent":self.sent,"total":TOTAL,"late":self.late,"error":self.error})
    }
    pub fn begin(&mut self, now: Instant, gain: u8, setup_motors: [u8; 2]) -> Result<(), String> {
        if self.active() {
            return Err("HD test already running".into());
        }
        if gain == 0 {
            return Err("HD gain is zero; increase it and apply feedback settings first".into());
        }
        self.sent = 0;
        self.error = None;
        self.late = 0;
        self.run = Some(Run {
            next: now,
            expires: now + Duration::from_secs(4),
            gain: gain.min(100),
            setup: 0,
            setup_motors: setup_motors.map(|m| m.min(16)),
        });
        Ok(())
    }
    /// Request finer Windows waits only for an explicitly started real probe.
    /// Synthetic tests never call this entry point.
    pub fn begin_hardware(
        &mut self,
        now: Instant,
        gain: u8,
        setup_motors: [u8; 2],
    ) -> Result<(), String> {
        self.begin(now, gain, setup_motors)?;
        self.timer = TimerPeriod::high_resolution();
        Ok(())
    }
    /// Cap the HID input wait while the explicit probe owns the output.
    pub fn input_timeout_ms(&self, now: Instant) -> u32 {
        self.run.as_ref().map_or(25, |r| {
            r.next
                .saturating_duration_since(now)
                .as_millis()
                .clamp(1, 3) as u32
        })
    }
    fn transmit(
        seq: &mut u8,
        counter: u8,
        index: Option<u8>,
        gain: u8,
        send: &mut impl FnMut(&mut Vec<u8>) -> Result<(), String>,
    ) -> Result<(), String> {
        let mut b = protocol::hd_probe_packet(*seq, counter, index, gain);
        *seq = (*seq + 1) & 15;
        send(&mut b)
    }
    /// One report at most per tick, preserving minimum separation even on late ticks.
    /// Some result only when a run has just terminated.
    pub fn tick(
        &mut self,
        now: Instant,
        seq: &mut u8,
        mut send: impl FnMut(&mut Vec<u8>) -> Result<(), String>,
    ) -> Option<Result<(), String>> {
        let r = self.run.as_mut()?;
        if now < r.next {
            return None;
        }
        if now >= r.expires {
            let err = format!(
                "HD transport timed out ({}/{TOTAL} reports submitted)",
                self.sent
            );
            self.cancel(seq, &mut send);
            self.error = Some(err.clone());
            return Some(Err(err));
        }
        if now.saturating_duration_since(r.next) > Duration::from_millis(4) {
            self.late = self.late.saturating_add(1);
        }
        // Real hardware confirmed HD works after ordinary rumble. Reproduce
        // that exact *mode transition* before each HD stream, including the
        // ordinary zero-stop packet and then neutral flags. A short tiny
        // start pulse is bounded in amplitude and respects requested gains.
        if r.setup < INIT_REPORTS {
            let setup = r.setup;
            let o = match setup {
                0 => protocol::Output {
                    rumble: Some(r.setup_motors),
                    ..Default::default()
                },
                1 => protocol::Output {
                    rumble: Some([0; 2]),
                    ..Default::default()
                },
                _ => protocol::Output::default(),
            };
            let mut b = o.packet(true, *seq);
            *seq = (*seq + 1) & 15;
            if let Err(e) = send(&mut b) {
                self.cancel(seq, &mut send);
                let err = format!("HD initialization {}/{}: {}", setup + 1, INIT_REPORTS, e);
                self.error = Some(err.clone());
                return Some(Err(err));
            }
            r.setup += 1;
            r.next = now + if setup == 0 { INIT_PULSE } else { PERIOD };
            return None;
        }
        // Recover small scheduler jitter without accumulating drift; never
        // send catch-up bursts. A major stall rebases rather than replaying backlog.
        let late = now.saturating_duration_since(r.next);
        r.next = if late >= PERIOD {
            now + PERIOD
        } else {
            (r.next + PERIOD).max(now + Duration::from_millis(8))
        };
        let index = (PRIME..PRIME + EFFECT)
            .contains(&self.sent)
            .then(|| (self.sent - PRIME) as u8);
        let result = Self::transmit(seq, self.sent as u8, index, r.gain, &mut send);
        match result {
            Ok(()) => {
                self.sent += 1;
                if self.sent == TOTAL {
                    self.run = None;
                    self.timer = None;
                    Some(Ok(()))
                } else {
                    None
                }
            }
            Err(e) => {
                self.cancel(seq, &mut send);
                let err = format!("HD transport {}/{}: {}", self.sent, TOTAL, e);
                self.error = Some(err.clone());
                Some(Err(err))
            }
        }
    }
    /// Only an active app-owned test is cancelled. A conventional zero-stop
    /// silences a potentially queued tail immediately, followed by neutral
    /// flags so subsequent native/HD output isn't held in classic rumble mode.
    pub fn cancel(
        &mut self,
        seq: &mut u8,
        mut send: impl FnMut(&mut Vec<u8>) -> Result<(), String>,
    ) {
        if self.run.take().is_none() {
            return;
        }
        self.timer = None;
        let _ = Self::transmit(seq, self.sent as u8, None, 0, &mut send);
        let mut zero = protocol::Output {
            rumble: Some([0, 0]),
            ..Default::default()
        }
        .packet(true, *seq);
        *seq = (*seq + 1) & 15;
        let _ = send(&mut zero);
        let mut neutral = protocol::Output::default().packet(true, *seq);
        *seq = (*seq + 1) & 15;
        let _ = send(&mut neutral);
        self.error = Some("HD test cancelled".into());
    }
    /// No HID access when device vanished.
    pub fn disconnected(&mut self) {
        if self.run.take().is_some() {
            self.timer = None;
            self.error = Some("HD test interrupted by disconnect".into())
        }
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn every_press_runs_complete_stereo_and_drains() {
        let start = Instant::now();
        let mut t = Test::default();
        let mut seq = 13;
        for run in 0..2 {
            let first_seq = seq;
            let at = start + Duration::from_secs(run * 5);
            t.begin(at, 100, [16, 11]).unwrap();
            let mut sent = Vec::new();
            // The same Output builder used by real ordinary buzz gives exact
            // flag/motor order. No HD frame can precede the transition.
            let prep = [
                protocol::Output {
                    rumble: Some([16, 11]),
                    ..Default::default()
                },
                protocol::Output {
                    rumble: Some([0; 2]),
                    ..Default::default()
                },
                protocol::Output::default(),
            ];
            for (i, when) in [at, at + INIT_PULSE, at + INIT_PULSE + PERIOD]
                .into_iter()
                .enumerate()
            {
                let expected = prep[i].packet(true, (first_seq + i as u8) & 15);
                assert!(t
                    .tick(when, &mut seq, |b| {
                        assert_eq!(*b, expected);
                        Ok(())
                    })
                    .is_none());
                assert!(t
                    .tick(when + Duration::from_micros(100), &mut seq, |_| panic!(
                        "init burst"
                    ))
                    .is_none());
            }
            assert_eq!(t.state()["sent"], 0);
            let wave_start = at + INIT_PULSE + PERIOD * 2;
            for i in 0..TOTAL {
                let now = wave_start + PERIOD * u32::from(i);
                let result = t.tick(now, &mut seq, |b| {
                    sent.push(b.clone());
                    Ok(())
                });
                assert_eq!(result.is_some(), i == TOTAL - 1);
                assert!(t
                    .tick(now + Duration::from_micros(100), &mut seq, |_| panic!(
                        "burst"
                    ))
                    .is_none());
            }
            assert!(!t.active());
            assert_eq!(sent.len(), TOTAL as usize);
            assert!(t.state()["error"].is_null());
            for (i, b) in sent.iter().enumerate() {
                assert_eq!(b[0], 0x32);
                assert_eq!(b[1], ((first_seq + INIT_REPORTS + i as u8) & 15) << 4);
                assert_eq!(b[10], i as u8);
                assert_eq!(b[138..], protocol::crc(0xa2, &b[..138]).to_le_bytes());
                if i < PRIME as usize || i >= (PRIME + EFFECT) as usize {
                    assert!(b[13..77].iter().all(|v| *v == 0))
                }
            }
            let peak = |i: usize, j: usize| {
                sent[PRIME as usize + i][13..77]
                    .chunks_exact(2)
                    .any(|x| x[j] != 0)
            };
            assert!(peak(15, 0));
            assert!(!peak(15, 1));
            assert!(peak(55, 1));
            assert!(!peak(55, 0));
        }
    }
    #[test]
    fn cancellation_and_failed_write_leave_silent_stop() {
        let at = Instant::now();
        let mut t = Test::default();
        let mut seq = 0;
        for failed in [false, true] {
            t.begin(at, 80, [16, 11]).unwrap();
            let mut sent = vec![];
            if failed {
                t.tick(at, &mut seq, |b| {
                    if sent.is_empty() {
                        sent.push(b.clone());
                        Err("simulated HID write".into())
                    } else {
                        sent.push(b.clone());
                        Ok(())
                    }
                })
                .unwrap()
                .unwrap_err();
                sent.remove(0);
            } else {
                t.cancel(&mut seq, |b| {
                    sent.push(b.clone());
                    Ok(())
                })
            }
            assert_eq!(sent.len(), 3);
            assert_eq!(sent[0][0], 0x32);
            assert!(sent[0][13..77].iter().all(|&v| v == 0));
            assert_eq!(sent[1][0], 0x31);
            assert_eq!(&sent[1][3..7], &[3, 0, 0, 0]);
            assert_eq!(sent[2][0], 0x31);
            assert!(sent[2][3..74].iter().all(|&v| v == 0));
            assert!(!t.active())
        }
        t.cancel(&mut seq, |_| panic!("no test owns path"));
    }
    #[test]
    fn late_wakeup_does_not_burst_and_zero_gain_does_not_start() {
        let at = Instant::now();
        let mut t = Test::default();
        let mut seq = 0;
        assert!(t.begin(at, 0, [0; 2]).is_err());
        assert!(!t.active());
        t.begin(at, 50, [0; 2]).unwrap();
        assert!(t.begin(at, 50, [0; 2]).is_err());
        for when in [at, at + INIT_PULSE, at + INIT_PULSE + PERIOD] {
            assert!(t
                .tick(when, &mut seq, |b| {
                    assert_eq!(b[0], 0x31);
                    assert_eq!(&b[5..7], &[0, 0]);
                    Ok(())
                })
                .is_none());
        }
        let late = at + Duration::from_millis(160);
        t.tick(late, &mut seq, |_| Ok(()));
        assert_eq!(t.state()["late"], 1);
        assert_eq!(t.input_timeout_ms(late), 3);
        assert!(t.tick(late, &mut seq, |_| panic!("burst")).is_none());
        assert!(t
            .tick(
                late + PERIOD - Duration::from_micros(1),
                &mut seq,
                |_| panic!("burst")
            )
            .is_none());
        t.tick(late + PERIOD, &mut seq, |_| Ok(()));
        assert_eq!(t.state()["sent"], 2);
        assert!(t
            .tick(at + Duration::from_secs(6), &mut seq, |_| Ok(()))
            .unwrap()
            .is_err());
        assert!(!t.active())
    }
    #[test]
    fn disconnect_requires_explicit_restart() {
        let mut t = Test::default();
        let now = Instant::now();
        let mut seq = 0;
        t.begin(now, 70, [16, 11]).unwrap();
        t.disconnected();
        assert!(t.tick(now, &mut seq, |_| panic!("disconnected")).is_none());
        assert!(!t.active());
        assert!(t.begin(now, 70, [16, 11]).is_ok());
    }
}
