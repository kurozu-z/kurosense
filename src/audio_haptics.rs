//! Explicit render-loopback to a verified DualSense quad endpoint. No audio storage or playback through speakers.
use serde_json::{json, Value};
use std::{
    collections::VecDeque,
    ffi::{c_char, c_void, CStr},
    ptr,
    sync::{
        atomic::{AtomicBool, Ordering},
        Arc, Mutex, MutexGuard,
    },
    thread::{self, JoinHandle},
    time::{Duration, Instant},
};
fn guard<T>(x: &Mutex<T>) -> MutexGuard<'_, T> {
    x.lock().unwrap_or_else(|e| e.into_inner())
}
type ListCb = extern "C" fn(*mut c_void, *const u16, *const u16, i32);
type Push = extern "C" fn(*mut c_void, *const f32, *const f32, u32, i32);
type Pull = extern "C" fn(*mut c_void, *mut f32, *mut f32, u32);
extern "C" {
    fn ks_ha_list(ctx: *mut c_void, callback: ListCb) -> i32;
    fn ks_ha_open(
        from: *const u16,
        to: *const u16,
        session: *mut *mut c_void,
        sr: *mut u32,
        tr: *mut u32,
        period: *mut u32,
    ) -> i32;
    fn ks_ha_pump(
        session: *mut c_void,
        ctx: *mut c_void,
        push: Push,
        pull: Pull,
        padding: *mut u32,
    ) -> i32;
    fn ks_ha_close(session: *mut c_void);
    fn ks_ha_stage() -> *const c_char;
}
fn checked(h: i32) -> Result<(), String> {
    if h >= 0 {
        Ok(())
    } else {
        let txt = unsafe { CStr::from_ptr(ks_ha_stage()) }.to_string_lossy();
        Err(format!("{txt} (WASAPI 0x{:08X})", h as u32))
    }
}
#[derive(Clone, Copy, Debug, PartialEq)]
struct Config {
    gain: f32,
    eq: [f32; 3],
    delay: u32,
    adaptive: bool,
}
impl Default for Config {
    fn default() -> Self {
        Self {
            gain: 50.,
            eq: [0.; 3],
            delay: 0,
            adaptive: true,
        }
    }
}
impl Config {
    fn update(&mut self, v: &Value) {
        if let Some(n) = v["gain"].as_f64() {
            self.gain = n.clamp(0., 100.) as f32
        }
        for i in 0..3 {
            if let Some(n) = v["eq"][i].as_f64() {
                self.eq[i] = n.clamp(-12., 12.) as f32
            }
        }
        if let Some(n) = v["delay_ms"].as_i64() {
            self.delay = n.clamp(0, 120) as u32
        }
        if let Some(b) = v["adaptive"].as_bool() {
            self.adaptive = b;
        }
    }
}
struct Live {
    running: bool,
    starting: bool,
    listing: bool,
    sources: Vec<Value>,
    targets: Vec<Value>,
    error: String,
    buf: u32,
    pad: u32,
    period: u32,
    under: u64,
    drop: u64,
    auto: u32,
    src: String,
    target: String,
    fallback: bool,
    motors: [u8; 2],
    motor_updated: Option<Instant>,
    cal_req: u32,
    cal: &'static str,
    gap: u32,
}
impl Default for Live {
    fn default() -> Self {
        Self {
            running: false,
            starting: false,
            listing: false,
            sources: vec![],
            targets: vec![],
            error: String::new(),
            buf: 0,
            pad: 0,
            period: 0,
            under: 0,
            drop: 0,
            auto: 0,
            src: String::new(),
            target: String::new(),
            fallback: false,
            motors: [0; 2],
            motor_updated: None,
            cal_req: 0,
            cal: "off",
            gap: 0,
        }
    }
}
#[derive(Default)]
pub struct Engine {
    live: Arc<Mutex<Live>>,
    cfg: Arc<Mutex<Config>>,
    cancel: Arc<AtomicBool>,
    task: Option<JoinHandle<()>>,
}
impl Engine {
    pub fn state(&self) -> Value {
        let s = guard(&self.live);
        let c = *guard(&self.cfg);
        json!({"running":s.running,"mode":if s.fallback{"rumble"}else{"hd"},"starting":s.starting,"listing":s.listing,"sources":s.sources,"targets":s.targets,"error":s.error,"buffer_ms":s.buf+s.pad,"app_buffer_ms":s.buf,"render_buffer_ms":s.pad,"engine_period_ms":s.period,"calibration":s.cal,"p95_gap_ms":s.gap,"auto_buffer_ms":s.auto,"underruns":s.under,"drops":s.drop,"source":s.src,"target":s.target,"gain":c.gain,"eq":c.eq,"delay_ms":c.delay,"adaptive":c.adaptive})
    }
    pub fn stop(&mut self) {
        self.cancel.store(true, Ordering::Release);
    }
    /// Returns conventional [strong/low, weak/high] magnitudes, not an HD report.
    /// A stale/silent engine cannot leave a motor running.
    pub fn rumble(&self) -> Option<[u8; 2]> {
        if self.cancel.load(Ordering::Acquire) {
            return None;
        }
        let s = guard(&self.live);
        if !s.running || !s.fallback {
            return None;
        }
        Some(
            if s.motor_updated
                .is_some_and(|t| t.elapsed() <= Duration::from_millis(80))
            {
                s.motors
            } else {
                [0; 2]
            },
        )
    }
    pub fn command(&mut self, v: &Value) {
        match v["op"].as_str().unwrap_or("") {
            "audio-list" => {
                if guard(&self.live).listing {
                    return;
                }
                guard(&self.live).listing = true;
                let live = self.live.clone();
                let res = thread::Builder::new()
                    .name("ks-audio-devices".into())
                    .spawn(move || {
                        let mut found = (Vec::<Value>::new(), Vec::<Value>::new());
                        let result = checked(unsafe {
                            ks_ha_list(
                                (&mut found as *mut (Vec<Value>, Vec<Value>)).cast(),
                                list_cb,
                            )
                        });
                        let mut s = guard(&live);
                        s.listing = false;
                        match result {
                            Ok(()) => {
                                s.sources = found.0;
                                s.targets = found.1;
                                if !s.running {
                                    s.error.clear()
                                }
                            }
                            Err(e) => s.error = e,
                        }
                    });
                if let Err(e) = res {
                    let mut s = guard(&self.live);
                    s.listing = false;
                    s.error = e.to_string();
                }
            }
            "audio-config" => guard(&self.cfg).update(v),
            "audio-calibrate" => {
                let mut s = guard(&self.live);
                if s.running && guard(&self.cfg).adaptive {
                    s.cal_req = s.cal_req.wrapping_add(1);
                    s.cal = "sampling";
                    s.gap = 0;
                }
            }
            "audio-stop" => self.stop(),
            "audio-start" => {
                if let Some(t) = &self.task {
                    if !t.is_finished() {
                        return;
                    }
                }
                if let Some(t) = self.task.take() {
                    let _ = t.join();
                }
                let fallback = match v["mode"].as_str().unwrap_or("hd") {
                    "rumble" => true,
                    "hd" => false,
                    _ => {
                        guard(&self.live).error = "Unknown audio output mode.".into();
                        return;
                    }
                };
                let source = v["source"].as_str().unwrap_or("");
                let target = if fallback {
                    "rumble:selected"
                } else {
                    v["target"].as_str().unwrap_or("")
                };
                if source.is_empty()
                    || target.is_empty()
                    || source.eq_ignore_ascii_case(target)
                    || [source, target]
                        .iter()
                        .any(|s| s.len() > 2048 || s.contains('\0'))
                {
                    guard(&self.live).error="Выбери два разных устройства: источник звука и четырёхканальный DualSense.".into();
                    return;
                }
                let mut s = guard(&self.live);
                // Require displayed discovery results, then reverify the live device in WASAPI.
                if !s.sources.iter().any(|e| e["id"] == source)
                    || (!fallback && !s.targets.iter().any(|e| e["id"] == target))
                {
                    s.error = "Устройство недоступно. Обнови список выходов.".into();
                    return;
                }
                guard(&self.cfg).update(v);
                s.src = source.to_owned();
                s.target = if fallback {
                    String::new()
                } else {
                    target.to_owned()
                };
                s.fallback = fallback;
                s.motor_updated = None;
                s.motors = [0; 2];
                s.error.clear();
                s.starting = true;
                s.under = 0;
                s.drop = 0;
                s.buf = 0;
                s.pad = 0;
                s.period = 0;
                s.auto = 0;
                s.cal = "off";
                s.gap = 0;
                drop(s);
                let from: Vec<u16> = source.encode_utf16().chain(Some(0)).collect();
                let to: Vec<u16> = target.encode_utf16().chain(Some(0)).collect();
                self.cancel = Arc::new(AtomicBool::new(false));
                let stop = self.cancel.clone();
                let cfg = self.cfg.clone();
                let live = self.live.clone();
                match thread::Builder::new()
                    .name("ks-tactile-loopback".into())
                    .spawn(move || {
                        let r = run(&from, &to, &cfg, &live, &stop, fallback);
                        let mut s = guard(&live);
                        s.running = false;
                        s.starting = false;
                        s.pad = 0;
                        s.buf = 0;
                        s.motors = [0; 2];
                        s.motor_updated = None;
                        if let Err(e) = r {
                            s.error = e;
                        }
                    }) {
                    Ok(t) => self.task = Some(t),
                    Err(e) => {
                        let mut s = guard(&self.live);
                        s.starting = false;
                        s.error = e.to_string();
                    }
                }
            }
            _ => {}
        }
    }
}
impl Drop for Engine {
    fn drop(&mut self) {
        self.stop();
    }
}
extern "C" fn list_cb(ctx: *mut c_void, i: *const u16, n: *const u16, target: i32) {
    unsafe fn wide(s: *const u16) -> String {
        if s.is_null() {
            return String::new();
        }
        let mut count = 0;
        while count < 8192 && *s.add(count) != 0 {
            count += 1;
        }
        String::from_utf16_lossy(std::slice::from_raw_parts(s, count))
    }
    unsafe {
        let found = &mut *ctx.cast::<(Vec<Value>, Vec<Value>)>();
        let e = json!({"id":wide(i),"name":wide(n)});
        if target != 0 {
            found.1.push(e)
        } else {
            found.0.push(e)
        }
    }
}
struct Session(*mut c_void);
impl Drop for Session {
    fn drop(&mut self) {
        unsafe { ks_ha_close(self.0) }
    }
}
fn run(
    from: &[u16],
    to: &[u16],
    cfg: &Mutex<Config>,
    live: &Mutex<Live>,
    stop: &AtomicBool,
    fallback: bool,
) -> Result<(), String> {
    if stop.load(Ordering::Acquire) {
        return Ok(());
    }
    let (mut p, mut sr, mut tr, mut period) = (ptr::null_mut(), 0, 0, 0);
    checked(unsafe {
        ks_ha_open(
            from.as_ptr(),
            to.as_ptr(),
            &mut p,
            &mut sr,
            &mut tr,
            &mut period,
        )
    })?;
    let s = Session(p);
    let mut dsp = Pipeline::new(sr, tr, period, *guard(cfg));
    dsp.motors = fallback;
    {
        let mut l = guard(live);
        l.starting = false;
        l.running = true;
        l.period = period;
    }
    let mut report = Instant::now();
    let mut motor_time = report;
    let mut req = guard(live).cal_req;
    let mut adaptive = false;
    let mut calibration: Option<Calibration> = None;
    while !stop.load(Ordering::Acquire) {
        dsp.configure(*guard(cfg));
        dsp.idle_check();
        let new_req = guard(live).cal_req;
        let tick = Instant::now();
        if dsp.cfg.adaptive && (!adaptive || new_req != req) {
            calibration = Some(Calibration::new(tick));
            let mut l = guard(live);
            l.cal = "sampling";
            l.gap = 0;
        } else if !dsp.cfg.adaptive && adaptive {
            calibration = None;
            let mut l = guard(live);
            l.cal = "off";
            l.gap = 0;
        }
        req = new_req;
        adaptive = dsp.cfg.adaptive;
        let before = dsp.last_input;
        let mut pad = 0;
        checked(unsafe {
            ks_ha_pump(
                s.0,
                (&mut dsp as *mut Pipeline).cast(),
                push_cb,
                pull_cb,
                &mut pad,
            )
        })?;
        if let Some(c) = &mut calibration {
            let now = Instant::now();
            if before != dsp.last_input && dsp.last_input.is_some() {
                c.packet(now);
            }
            if now.duration_since(c.start) >= Duration::from_secs(3) {
                let choice = c.estimate(dsp.period);
                let mut l = guard(live);
                if let Some((gap, extra)) = choice {
                    l.gap = gap;
                    l.cal = "done";
                    dsp.auto_ms = extra;
                    dsp.reset_stream();
                } else {
                    l.cal = "insufficient";
                    l.gap = 0;
                }
                calibration = None;
            }
        }
        if fallback {
            // Consume envelope frames at wall-clock rate even while the source is
            // paused. Never leave the last nonzero motor load latched.
            let n = (motor_time.elapsed().as_millis() / 5).min(44) as usize;
            if n > 0 {
                let mut a = [0f32; 44];
                let mut b = [0f32; 44];
                dsp.pull(&mut a[..n], &mut b[..n]);
                let mut s = guard(live);
                s.motors = [
                    (a[n - 1] * 255.).round() as u8,
                    (b[n - 1] * 255.).round() as u8,
                ];
                s.motor_updated = Some(Instant::now());
                if n == 44 {
                    motor_time = Instant::now();
                } else {
                    motor_time += Duration::from_millis(n as u64 * 5);
                }
            }
        }
        if report.elapsed() >= Duration::from_millis(150) {
            let mut l = guard(live);
            l.under = dsp.underruns;
            l.drop = dsp.drops;
            l.buf = dsp.ms(dsp.ring.len());
            l.pad = dsp.ms(pad as usize);
            l.auto = dsp.auto_ms;
            report = Instant::now();
        }
    }
    Ok(())
}
extern "C" fn push_cb(
    ctx: *mut c_void,
    left: *const f32,
    right: *const f32,
    n: u32,
    discontinuity: i32,
) {
    unsafe {
        let d = &mut *ctx.cast::<Pipeline>();
        if discontinuity != 0 {
            d.reset_stream();
        }
        let l = std::slice::from_raw_parts(left, n as usize);
        let r = std::slice::from_raw_parts(right, n as usize);
        d.push(l, r);
    }
}
extern "C" fn pull_cb(ctx: *mut c_void, left: *mut f32, right: *mut f32, n: u32) {
    unsafe {
        let d = &mut *ctx.cast::<Pipeline>();
        let l = std::slice::from_raw_parts_mut(left, n as usize);
        let r = std::slice::from_raw_parts_mut(right, n as usize);
        d.pull(l, r);
    }
}
// Observe the timing of capture-packet delivery, not USB/BT radio or speaker delay.
struct Calibration {
    start: Instant,
    last: Option<Instant>,
    bins: [u16; 121],
    count: u32,
}
impl Calibration {
    fn new(start: Instant) -> Self {
        Self {
            start,
            last: None,
            bins: [0; 121],
            count: 0,
        }
    }
    fn packet(&mut self, t: Instant) {
        if let Some(last) = self.last {
            let ms = t.saturating_duration_since(last).as_millis() as usize;
            if (1..=120).contains(&ms) {
                self.bins[ms] = self.bins[ms].saturating_add(1);
                self.count += 1;
            }
        }
        self.last = Some(t);
    }
    fn estimate(&self, period: u32) -> Option<(u32, u32)> {
        if self.count < 32 {
            return None;
        }
        let limit = (self.count * 95).div_ceil(100);
        let mut n = 0;
        for (i, k) in self.bins.iter().enumerate() {
            n += u32::from(*k);
            if n >= limit {
                let gap = i as u32;
                return Some((gap, (gap.saturating_sub(period) + 2).clamp(2, 60)));
            }
        }
        None
    }
}
#[derive(Default, Clone, Copy)]
struct Channel {
    dc: f32,
    low: f32,
    mid: f32,
    env: [f32; 3],
}
struct Pipeline {
    sr: u32,
    tr: u32,
    period: u32,
    motors: bool,
    cfg: Config,
    weight: [f32; 3],
    chan: [Channel; 2],
    alpha: [f32; 3],
    attack: f32,
    release: f32,
    sample_acc: u64,
    phase: [f32; 2],
    ring: VecDeque<[f32; 2]>,
    max: usize,
    primed: bool,
    underruns: u64,
    drops: u64,
    auto_ms: u32,
    last_input: Option<Instant>,
    healthy: u64,
}
fn coeff(hz: f32, rate: u32) -> f32 {
    1. - (-std::f32::consts::TAU * hz / rate as f32).exp()
}
impl Pipeline {
    fn new(sr: u32, tr: u32, period: u32, cfg: Config) -> Self {
        let max = (tr as usize) * 220 / 1000;
        let mut d = Self {
            sr,
            tr,
            period: period.clamp(2, 25),
            motors: false,
            cfg,
            weight: [0.; 3],
            chan: [Channel::default(); 2],
            alpha: [coeff(16., sr), coeff(100., sr), coeff(400., sr)],
            attack: coeff(35., sr),
            release: coeff(9., sr),
            sample_acc: 0,
            phase: [0.; 2],
            ring: VecDeque::with_capacity(max),
            max,
            primed: false,
            underruns: 0,
            drops: 0,
            auto_ms: 0,
            last_input: None,
            healthy: 0,
        };
        d.weights();
        d
    }
    fn weights(&mut self) {
        for k in 0..3 {
            self.weight[k] = 10f32.powf(self.cfg.eq[k] / 20.)
        }
    }
    fn configure(&mut self, c: Config) {
        if self.cfg != c {
            let eq = self.cfg.eq != c.eq;
            let delay = self.cfg.delay != c.delay;
            self.cfg = c;
            if eq {
                self.weights()
            }
            if !c.adaptive {
                self.auto_ms = 0;
            }
            if delay {
                self.reset_stream()
            }
        }
    }
    fn reset_stream(&mut self) {
        self.ring.clear();
        self.primed = false;
        self.sample_acc = 0;
        self.chan = [Channel::default(); 2];
        self.last_input = None;
        self.healthy = 0;
    }
    fn idle_check(&mut self) {
        if self
            .last_input
            .is_some_and(|t| t.elapsed() > Duration::from_millis(250))
        {
            self.reset_stream();
        }
    }
    fn ms(&self, n: usize) -> u32 {
        ((n as u64 * 1000) / self.tr as u64) as u32
    }
    fn preroll(&self) -> usize {
        (self.tr as usize * (self.period + self.cfg.delay + self.auto_ms) as usize / 1000).max(1)
    }
    fn push(&mut self, l: &[f32], r: &[f32]) {
        self.last_input = Some(Instant::now());
        for (&lv, &rv) in l.iter().zip(r) {
            let mut energies = [[0.; 2]; 2];
            for (c, v) in [lv, rv].into_iter().enumerate() {
                let x = if v.is_finite() { v.clamp(-2., 2.) } else { 0. };
                let ch = &mut self.chan[c];
                ch.dc += self.alpha[0] * (x - ch.dc);
                let x = x - ch.dc;
                ch.low += self.alpha[1] * (x - ch.low);
                ch.mid += self.alpha[2] * (x - ch.mid);
                for (k, y) in [ch.low, ch.mid - ch.low, x - ch.mid]
                    .into_iter()
                    .enumerate()
                {
                    let a = y.abs();
                    let t = if a > ch.env[k] {
                        self.attack
                    } else {
                        self.release
                    };
                    ch.env[k] += t * (a - ch.env[k]);
                }
                energies[c][0] = ch.env[0] * self.weight[0];
                energies[c][1] =
                    0.48 * ch.env[1] * self.weight[1] + 0.14 * ch.env[2] * self.weight[2];
            }
            self.sample_acc += self.tr as u64;
            while self.sample_acc >= self.sr as u64 {
                self.sample_acc -= self.sr as u64;
                let y = if self.motors {
                    // No audible carrier; the two asymmetric ordinary motors represent low/high energy.
                    let lo = energies[0][0].max(energies[1][0]) * 3.;
                    let hi = energies[0][1].max(energies[1][1]) * 4.;
                    [lo / (1. + lo), hi / (1. + hi)]
                } else {
                    let oscillators = [self.phase[0].sin(), self.phase[1].sin()];
                    for (k, hz) in [65., 145.].into_iter().enumerate() {
                        self.phase[k] += std::f32::consts::TAU * hz / self.tr as f32;
                        if self.phase[k] >= std::f32::consts::TAU {
                            self.phase[k] -= std::f32::consts::TAU;
                        }
                    }
                    let mut y = [0.; 2];
                    for c in 0..2 {
                        let t = oscillators[0] * energies[c][0] + oscillators[1] * energies[c][1];
                        y[c] = 0.62 * t / (1. + t.abs());
                    }
                    y
                };
                if self.ring.len() == self.max {
                    self.ring.pop_front();
                    self.drops += 1;
                }
                self.ring.push_back(y);
            }
        }
    }
    fn pull(&mut self, l: &mut [f32], r: &mut [f32]) {
        // Silence from a stopped source is not a link underrun.
        let active = self
            .last_input
            .is_some_and(|t| t.elapsed() < Duration::from_millis((self.period * 2 + 3) as u64));
        if !self.primed && self.ring.len() >= self.preroll() {
            self.primed = true;
        }
        let mut ready = self.primed;
        for (a, b) in l.iter_mut().zip(r) {
            let mut y = [0.; 2];
            if ready {
                if let Some(v) = self.ring.pop_front() {
                    y = v;
                    self.healthy += 1;
                } else {
                    ready = false;
                    self.primed = false;
                    if active {
                        self.underruns += 1;
                        if self.cfg.adaptive {
                            self.auto_ms = (self.auto_ms + self.period.min(8)).min(60);
                        }
                    }
                    self.healthy = 0;
                }
            }
            *a = y[0] * self.cfg.gain * 0.01;
            *b = y[1] * self.cfg.gain * 0.01;
        }
        // A long, uninterrupted stream allows one small reduction at a time. Account
        // for removed queue depth; this metric estimates buffering, not wireless transit.
        if self.cfg.adaptive && self.healthy >= 30 * self.tr as u64 && self.auto_ms > 0 {
            self.auto_ms -= 1;
            self.healthy = 0;
            let excess = self.ring.len().saturating_sub(self.preroll());
            let n = excess.min(self.tr as usize / 1000);
            for _ in 0..n {
                self.ring.pop_front();
            }
            self.drops += n as u64;
        }
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    fn cfg() -> Config {
        Config {
            gain: 100.,
            ..Default::default()
        }
    }
    #[test]
    fn defaults_do_not_start_capture_or_playback() {
        let e = Engine::default();
        let s = e.state();
        assert_eq!(s["running"], false);
        assert_eq!(s["starting"], false);
        assert_eq!(s["sources"], json!([]));
        assert_eq!(s["targets"], json!([]));
    }
    #[test]
    fn unknown_or_matching_routes_never_open() {
        let mut e = Engine::default();
        for (a, b) in [("same", "same"), ("a", "b"), ("a", "")] {
            e.command(&json!({"op":"audio-start","source":a,"target":b}));
            assert!(e.task.is_none());
            assert!(!e.state()["error"].as_str().unwrap().is_empty());
        }
    }
    #[test]
    fn rumble_defaults_off_and_requires_source() {
        let mut e = Engine::default();
        e.command(&json!({"op":"audio-start","mode":"rumble"}));
        assert!(e.task.is_none());
        assert_eq!(e.rumble(), None);
        {
            let mut state = guard(&e.live);
            state.running = true;
            state.fallback = true;
            state.motors = [90, 33];
            state.motor_updated = Some(Instant::now());
        }
        assert_eq!(e.rumble(), Some([90, 33]));
        guard(&e.live).motor_updated = Some(Instant::now() - Duration::from_secs(1));
        assert_eq!(e.rumble(), Some([0; 2]));
        e.stop();
        assert_eq!(e.rumble(), None);
    }
    #[test]
    fn rumble_is_nonnegative_banded_envelope_not_hd_waveform() {
        let mut d = Pipeline::new(48000, 200, 10, cfg());
        d.motors = true;
        let l: Vec<_> = (0..4800)
            .map(|i| (i as f32 * std::f32::consts::TAU * 50. / 48000.).sin())
            .collect();
        d.push(&l, &l);
        assert_eq!(d.ring.len(), 20);
        assert!(d
            .ring
            .iter()
            .all(|f| f[0] >= 0. && f[0] <= 1. && f[1] >= 0. && f[1] <= 1.));
        assert!(d.ring.back().unwrap()[0] > d.ring.back().unwrap()[1]);
    }
    #[test]
    fn clamp_all_configuration_ranges() {
        let mut c = Config::default();
        c.update(&json!({"gain":500,"eq":[-40,1,80],"delay_ms":-2,"adaptive":false}));
        assert_eq!(
            c,
            Config {
                gain: 100.,
                eq: [-12., 1., 12.],
                delay: 0,
                adaptive: false
            }
        );
    }
    #[test]
    fn silence_finite_isolated_stereo() {
        let mut d = Pipeline::new(48000, 48000, 10, cfg());
        let z = vec![0.; 960];
        let mut x = vec![0.; 960];
        x[0] = 1.;
        x[419] = f32::NAN;
        d.push(&x, &z);
        let (mut a, mut b) = (z.clone(), z.clone());
        d.pull(&mut a, &mut b);
        assert!(a.iter().any(|v| v.abs() > 0.000001));
        assert!(a.iter().all(|v| v.is_finite() && v.abs() <= 0.62));
        assert!(b.iter().all(|v| *v == 0.));
        d.push(&x, &x);
        d.configure(Config { gain: 0., ..cfg() });
        d.pull(&mut a, &mut b);
        assert!(a.iter().chain(&b).all(|v| *v == 0.));
    }
    #[test]
    fn resamples_and_bounds_lag_and_memory() {
        let mut d = Pipeline::new(44100, 48000, 10, cfg());
        let z = vec![0.; 441];
        d.push(&z, &z);
        assert_eq!(d.ring.len(), 480);
        for _ in 0..40 {
            d.push(&z, &z);
        }
        assert_eq!(d.ring.len(), 10560);
        assert!(d.drops > 0);
    }
    #[test]
    fn eq_changes_tactile_amplitude_not_carrier_pitch() {
        fn energy(db: f32) -> f32 {
            let mut d = Pipeline::new(
                48000,
                48000,
                5,
                Config {
                    eq: [db, 0., 0.],
                    ..cfg()
                },
            );
            let x: Vec<_> = (0..4800)
                .map(|i| 0.1 * (2. * std::f32::consts::PI * 50. * i as f32 / 48000.).sin())
                .collect();
            d.push(&x, &x);
            let mut l = vec![0.; 4800];
            let mut r = l.clone();
            d.pull(&mut l, &mut r);
            l.iter().map(|x| x * x).sum::<f32>()
        }
        assert!(energy(9.) > energy(-9.) * 3.);
    }
    #[test]
    fn calibration_uses_packet_timing_and_rejects_missing_samples() {
        let start = Instant::now();
        let mut c = Calibration::new(start);
        assert_eq!(c.estimate(10), None);
        let mut t = start;
        for i in 0..100 {
            c.packet(t);
            t += Duration::from_millis(if i % 5 == 0 { 22 } else { 10 });
        }
        assert_eq!(c.estimate(10), Some((22, 14)));
    }
    #[test]
    fn adaptive_tracks_software_starvation_only() {
        let mut d = Pipeline::new(48000, 48000, 10, cfg());
        let z = vec![0.; 480];
        d.push(&z, &z);
        let mut l = vec![0.; 960];
        let mut r = l.clone();
        d.pull(&mut l, &mut r);
        assert_eq!(d.underruns, 1);
        assert_eq!(d.auto_ms, 8);
        d.last_input = Some(Instant::now() - Duration::from_secs(1));
        d.idle_check();
        d.pull(&mut l, &mut r);
        assert_eq!(d.underruns, 1);
        d.configure(Config {
            adaptive: false,
            delay: 100,
            ..cfg()
        });
        assert_eq!(d.auto_ms, 0);
        assert_eq!(d.preroll(), 5280);
    }
}

#[cfg(test)]
mod device_qa {
    use super::*;
    #[test]
    #[ignore = "Local metadata check only; no streams or output are opened"]
    fn enumerate_active_endpoints_without_capture() {
        let mut engine = Engine::default();
        engine.command(&json!({"op":"audio-list"}));
        for _ in 0..1000 {
            let s = engine.state();
            if s["listing"] == false {
                println!(
                    "sources={}, verified_quad_targets={}, error={}",
                    s["sources"].as_array().unwrap().len(),
                    s["targets"].as_array().unwrap().len(),
                    s["error"]
                );
                assert_eq!(s["running"], false);
                assert_eq!(s["error"], "");
                assert!(s["sources"]
                    .as_array()
                    .unwrap()
                    .iter()
                    .all(|a| !s["targets"]
                        .as_array()
                        .unwrap()
                        .iter()
                        .any(|b| a["id"] == b["id"])));
                return;
            }
            std::thread::sleep(Duration::from_millis(5));
        }
        panic!("endpoint discovery did not return");
    }
}
