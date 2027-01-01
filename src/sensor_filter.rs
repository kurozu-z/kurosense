// Only drives the on-screen instrument and pose; never used for HID or game input.
const GYRO_LSB: f32 = 16.4;
const ACCEL_LSB: f32 = 8192.;
const STALL_S: f32 = 0.09;
const DISPLAY_PERIOD: f32 = 0.10;

#[derive(Clone, Copy, Default)]
pub struct Values {
    pub gyro: [f32; 3],  // deg/s
    pub accel: [f32; 3], // g, including gravity
}

#[derive(Default)]
struct Calibration {
    seconds: f32,
    gravity_at_start: Option<[f32; 3]>,
    weighted_gyro: [f32; 3],
}

impl Calibration {
    fn include(&mut self, gyro: [f32; 3], accel: [f32; 3], dt: f32) -> bool {
        let base = *self.gravity_at_start.get_or_insert(accel);
        if norm(gyro) > 1.25
            || !(0.92..=1.08).contains(&norm(accel))
            || norm(difference(accel, base)) > 0.065
        {
            return false;
        }
        self.seconds += dt;
        for (sum, g) in self.weighted_gyro.iter_mut().zip(gyro) {
            *sum += g * dt;
        }
        true
    }
}

#[derive(Default)]
pub struct Readout {
    bias: [f32; 3],
    calibration: Option<Calibration>,
    filtered: Values,
    shown: Option<Values>,
    pose_gyro: [f32; 3],
    since_display: f32,
    fast_gyro: f32,
    fast_accel: f32,
}

fn norm(x: [f32; 3]) -> f32 {
    x.iter().map(|v| v * v).sum::<f32>().sqrt()
}
fn difference(x: [f32; 3], y: [f32; 3]) -> [f32; 3] {
    std::array::from_fn(|i| x[i] - y[i])
}

fn follow(current: &mut [f32; 3], sample: [f32; 3], dt: f32, tau: f32) {
    let w = -(-dt / tau).exp_m1();
    for (v, new) in current.iter_mut().zip(sample) {
        *v += (new - *v) * w;
    }
}

// Keep quiet digits readable; cross over continuously to a faster envelope on deliberate movement.
fn display_tau(delta: f32, quiet: f32, lively: f32, time_left: &mut f32, dt: f32) -> f32 {
    if delta >= lively {
        *time_left = 0.16;
    } else {
        *time_left = (*time_left - dt).max(0.);
    }
    if *time_left > 0. {
        return 0.020;
    }
    let t = ((delta - quiet) / (lively - quiet)).clamp(0., 1.);
    0.18 + (0.020 - 0.18) * t
}

impl Readout {
    // A deliberate centering gesture is the only time we learn bias. A constant slow pan
    // is indistinguishable from yaw drift from the IMU alone; never continuously learn it away.
    pub fn center(&mut self) {
        self.calibration = Some(Calibration::default());
    }
    pub fn latest(&self) -> Option<Values> {
        self.shown
    }

    pub fn sample(&mut self, raw_gyro: [i16; 3], raw_accel: [i16; 3], dt: f32) -> [i16; 3] {
        let gyro = raw_gyro.map(|v| v as f32 / GYRO_LSB);
        let accel = raw_accel.map(|v| v as f32 / ACCEL_LSB);
        let gap = !dt.is_finite() || !(0.0..=STALL_S).contains(&dt);
        if gap || self.shown.is_none() {
            if gap {
                self.calibration = None;
            }
            let g = difference(gyro, self.bias);
            self.filtered = Values { gyro: g, accel };
            self.shown = Some(self.filtered);
            self.pose_gyro = g;
            self.since_display = 0.;
            self.fast_gyro = 0.;
            self.fast_accel = 0.;
            return [0; 3]; // The angular displacement before this first sample is unknown.
        }
        if let Some(c) = &mut self.calibration {
            if !c.include(gyro, accel, dt) {
                self.calibration = None;
            } else if c.seconds >= 0.65 {
                let b = c.weighted_gyro.map(|v| v / c.seconds);
                let shift = difference(b, self.bias);
                self.filtered.gyro = difference(self.filtered.gyro, shift);
                self.pose_gyro = difference(self.pose_gyro, shift);
                self.bias = b;
                self.calibration = None;
            }
        }
        let gyro = difference(gyro, self.bias);
        let gt = display_tau(
            norm(difference(gyro, self.filtered.gyro)),
            1.8,
            14.,
            &mut self.fast_gyro,
            dt,
        );
        let at = display_tau(
            norm(difference(accel, self.filtered.accel)),
            0.046,
            0.20,
            &mut self.fast_accel,
            dt,
        );
        follow(&mut self.filtered.gyro, gyro, dt, gt);
        follow(&mut self.filtered.accel, accel, dt, at);
        self.since_display += dt;
        if self.since_display >= DISPLAY_PERIOD {
            self.since_display %= DISPLAY_PERIOD;
            self.shown = Some(self.filtered);
        }
        // Separate fast path for geometry, not the slower numerical display.
        follow(&mut self.pose_gyro, gyro, dt, 0.006);
        self.pose_gyro.map(|v| (v * GYRO_LSB).round() as i16)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    const FLAT: [i16; 3] = [0, 8192, 0];

    fn run(f: &mut Readout, g: [i16; 3], a: [i16; 3], n: usize, dt: f32) {
        for _ in 0..n {
            f.sample(g, a, dt);
        }
    }

    #[test]
    fn resting_numbers_stabilize_without_erasing_gravity() {
        let mut f = Readout::default();
        let mut prev = None;
        let mut flips = 0;
        for i in 0..3000 {
            let odd = ((i / 7) % 2) == 1;
            let g = if odd { [-14, 9, -10] } else { [1, 2, -1] };
            let a = if odd {
                [120, 8340, 1374]
            } else {
                [-92, 7941, 1131]
            };
            f.sample(g, a, 0.002);
            if i > 600 {
                let s = f.latest().unwrap();
                let numbers = [s.gyro[0].round() as i32, (s.accel[1] * 100.).round() as i32];
                if prev.is_some_and(|p| p != numbers) {
                    flips += 1;
                }
                prev = Some(numbers);
            }
        }
        assert!(flips <= 1, "idle display flipped {flips} times");
        let s = f.latest().unwrap();
        assert!((s.accel[1] - 0.994).abs() < 0.007);
        assert!((s.accel[2] - 0.153).abs() < 0.004);
        assert!((-0.46..-0.34).contains(&s.gyro[0]));
    }

    #[test]
    fn visible_turn_is_fast_and_report_cadence_independent() {
        for dt in [0.001, 0.004, 0.016] {
            let mut f = Readout::default();
            run(&mut f, [0; 3], FLAT, 80, dt);
            let mut t = 0.;
            let mut pose = [0; 3];
            while t < 0.032 {
                pose = f.sample([1476, 0, 0], FLAT, dt);
                t += dt;
            }
            assert!((pose[0] as f32 / 16.4) > 85., "{dt} {pose:?}");
            run(&mut f, [1476, 0, 0], FLAT, (0.18 / dt) as usize, dt);
            assert!((f.latest().unwrap().gyro[0] - 90.).abs() < 1.);
        }
    }

    #[test]
    fn calibration_requires_explicit_center_and_continuous_stillness() {
        let mut f = Readout::default();
        run(&mut f, [10, -4, 5], FLAT, 800, 0.002);
        assert!(f.latest().unwrap().gyro[0] > 0.5);
        f.center();
        run(&mut f, [10, -4, 5], FLAT, 470, 0.002);
        assert!(f.latest().unwrap().gyro.iter().all(|x| x.abs() < 0.025));
        run(&mut f, [26, -4, 5], FLAT, 1000, 0.002);
        assert!(
            (f.latest().unwrap().gyro[0] - 16. / 16.4).abs() < 0.03,
            "constant slow yaw is not learned as bias"
        );
    }

    #[test]
    fn moving_or_jolting_during_center_never_calibrates() {
        for (g, a) in [
            ([82, 0, 0], FLAT),
            ([7, 0, 0], [1000, 8100, 0]),
            ([7, 0, 0], [0, 16384, 0]),
        ] {
            let mut f = Readout::default();
            run(&mut f, [7, 0, 0], FLAT, 20, 0.004);
            f.center();
            run(&mut f, [7, 0, 0], FLAT, 40, 0.004);
            f.sample(g, a, 0.004);
            run(&mut f, [7, 0, 0], FLAT, 400, 0.004);
            assert!(f.latest().unwrap().gyro[0] > 0.38, "{g:?} {a:?}");
        }
    }

    #[test]
    fn no_imaginary_rotation_after_stall_and_no_state_between_devices() {
        let mut f = Readout::default();
        assert!(f.latest().is_none());
        run(&mut f, [900, 0, 0], FLAT, 10, 0.004);
        assert_eq!(f.sample([0; 3], [0, 0, 8192], 0.75), [0; 3]);
        let now = f.latest().unwrap();
        assert_eq!(now.gyro, [0.; 3]);
        assert_eq!(now.accel, [0., 0., 1.]);
        f = Readout::default();
        assert!(f.latest().is_none());
        assert_eq!(f.sample([123, 0, 0], FLAT, 0.002), [0; 3]);
    }
}

// Numeric stick coordinates on Home only. The HID data, stick animation, game
// routes, configured deadzone, and raw diagnostics continue to use the raw ADC.
#[derive(Default)]
struct StickAxis {
    initialized: bool,
    centered: bool,
    escaping: Option<f32>,
    value: f32,
    shown: i16,
    last_raw: i16,
    stable_for: f32,
    fast_left: f32,
}
impl StickAxis {
    const CENTER_ENTER: i16 = 4;
    const CENTER_EXIT: i16 = 7;
    fn sample(&mut self, raw: i16, dt: f32) -> i16 {
        if !self.initialized {
            self.initialized = true;
            self.centered = raw.abs() <= Self::CENTER_ENTER;
            self.last_raw = raw;
            self.shown = if self.centered { 0 } else { raw };
            self.value = f32::from(self.shown);
            return self.shown;
        }
        if self.centered {
            if raw.abs() >= Self::CENTER_EXIT {
                // Reject single small excursions. Deliberate larger motion leaves
                // center immediately, so a quick flick still shows without delay.
                let observed = match &mut self.escaping {
                    Some(seconds) => {
                        *seconds += dt;
                        *seconds
                    }
                    None => {
                        self.escaping = Some(0.);
                        0.
                    }
                };
                if raw.abs() >= 16 || observed >= 0.008 {
                    self.centered = false;
                    self.escaping = None;
                    self.value = f32::from(raw);
                    self.shown = raw;
                    self.stable_for = 0.;
                    self.last_raw = raw;
                }
            } else {
                self.escaping = None;
            }
            return self.shown;
        }
        if raw.abs() <= Self::CENTER_ENTER {
            self.centered = true;
            self.escaping = None;
            self.value = 0.;
            self.shown = 0;
            self.last_raw = raw;
            self.stable_for = 0.;
            return 0;
        }
        if raw == self.last_raw {
            self.stable_for += dt;
        } else {
            self.stable_for = 0.;
            self.last_raw = raw;
        }
        let delta = f32::from(raw) - self.value;
        if delta.abs() > 8. {
            self.fast_left = 0.06;
        } else {
            self.fast_left = (self.fast_left - dt).max(0.);
        }
        let tau = if self.fast_left > 0. { 0.012 } else { 0.065 };
        self.value += delta * -(-dt / tau).exp_m1();
        let candidate = self.value.round() as i16;
        if (candidate - self.shown).abs() >= 2 {
            self.shown = candidate;
        }
        // A held real position should eventually show its exact coordinate, even
        // if the final movement is a single count. Oscillating ADC jitter does not.
        if self.stable_for >= 0.12 {
            self.value = f32::from(raw);
            self.shown = raw;
        }
        self.shown
    }
}
#[derive(Default)]
pub struct StickReadout {
    axes: [StickAxis; 4],
}
impl StickReadout {
    pub fn sample(&mut self, raw: [u8; 4], dt: f32) -> [i16; 4] {
        // No samples across a stall: initialize from fresh input, not stale coordinates.
        let dt = if !dt.is_finite() || !(0. ..=0.10).contains(&dt) {
            *self = Self::default();
            0.
        } else {
            dt
        };
        std::array::from_fn(|i| self.axes[i].sample(i16::from(raw[i]) - 128, dt))
    }
}

#[cfg(test)]
mod stick_tests {
    use super::*;
    #[test]
    fn center_is_stable_at_usb_and_bt_cadences() {
        for dt in [0.001, 0.004, 0.016] {
            let mut s = StickReadout::default();
            assert_eq!(s.sample([128; 4], dt), [0; 4]);
            let noise = [-4, 3, 5, -5, 0, 2, -2, 4, 0, -5, 6, -6];
            for n in 0..1024 {
                let raw = std::array::from_fn(|i| (128 + noise[(n + i * 3) % noise.len()]) as u8);
                assert_eq!(s.sample(raw, dt), [0; 4]);
            }
            // An isolated 7-count spike is insufficient to leave center.
            assert_eq!(s.sample([135, 121, 128, 128], dt), [0; 4]);
            assert_eq!(s.sample([128; 4], dt), [0; 4]);
            // A sustained small, deliberate motion is visible within 8ms plus one packet.
            let mut elapsed = 0.;
            let mut out = [0; 4];
            for _ in 0..32 {
                out = s.sample([136, 120, 128, 128], dt);
                elapsed += dt;
                if out[0] != 0 {
                    break;
                }
            }
            assert_eq!(out, [8, -8, 0, 0]);
            assert!(elapsed <= 0.008 + 2. * dt + 0.0001);
            // No bouncing near enter/exit thresholds after centering.
            assert_eq!(s.sample([132, 124, 128, 128], dt), [0; 4]);
            for _ in 0..8 {
                assert_eq!(s.sample([134, 122, 128, 128], dt), [0; 4]);
            }
        }
    }
    #[test]
    fn flips_and_extremes_follow_deliberate_motion_quickly() {
        for dt in [0.001, 0.004, 0.016] {
            let mut s = StickReadout::default();
            s.sample([128; 4], dt);
            assert_eq!(s.sample([255, 0, 192, 64], dt), [127, -128, 64, -64]);
            let mut moved = [0; 4];
            let mut elapsed = 0.;
            while elapsed < 0.048 {
                moved = s.sample([0, 255, 64, 192], dt);
                elapsed += dt;
            }
            for (got, want) in moved.into_iter().zip([-128, 127, -64, 64]) {
                assert!((got - want).abs() < 8, "dt={dt} got={got} want={want}");
            }
            for _ in 0..(0.160f32 / dt).ceil() as usize {
                moved = s.sample([0, 255, 64, 192], dt);
            }
            assert_eq!(moved, [-128, 127, -64, 64]);
            assert_eq!(s.sample([127, 130, 125, 132], dt), [0; 4]);
        }
    }
    #[test]
    fn held_coordinate_does_not_flicker_but_one_count_settles() {
        let mut s = StickReadout::default();
        assert_eq!(s.sample([170, 90, 230, 15], 0.004), [42, -38, 102, -113]);
        for i in 0..1500 {
            let n = if i % 3 == 0 {
                1
            } else if i % 3 == 1 {
                -1
            } else {
                0
            };
            assert_eq!(
                s.sample(
                    [
                        (170 + n) as u8,
                        (90 + n) as u8,
                        (230 - n) as u8,
                        (15 - n) as u8
                    ],
                    0.004
                ),
                [42, -38, 102, -113]
            );
        }
        let mut out = [0; 4];
        for _ in 0..40 {
            out = s.sample([171, 89, 231, 14], 0.004);
        }
        assert_eq!(out, [43, -39, 103, -114]);
    }
    #[test]
    fn reconnect_or_stall_never_preserves_old_coordinates() {
        let mut s = StickReadout::default();
        assert_eq!(s.sample([255, 0, 192, 64], 0.004), [127, -128, 64, -64]);
        assert_eq!(s.sample([128; 4], 1.0), [0; 4]);
        assert_eq!(s.sample([180, 70, 250, 5], 0.004), [52, -58, 122, -123]);
        s = StickReadout::default();
        assert_eq!(s.sample([128, 129, 127, 128], 0.004), [0; 4]);
        assert_eq!(s.sample([0, 255, 128, 128], f32::NAN), [-128, 127, 0, 0]);
    }
}
