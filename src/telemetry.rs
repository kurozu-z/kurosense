//! Fresh HID input reports measured in the receiving process (not USB polling rate,
//! physical input latency, radio RSSI or loss). Create one meter per physical connection.
use std::time::{Duration, Instant};

const WINDOW: usize = 512;
const BREAK: Duration = Duration::from_millis(500);
const MIN_SAMPLES: usize = 4;

#[derive(Clone, Debug, Default)]
pub struct ReportStats {
    pub hz: Option<f64>,
    pub mean_ms: Option<f64>,
    pub jitter_ms: Option<f64>,
    pub p95_ms: Option<f64>,
    /// Number of adjacent report intervals, not the number of packets ever received.
    pub samples: usize,
    pub age_ms: Option<u64>,
    /// Discontinuities >= 500 ms since connection. Not a packet-loss counter.
    pub gaps: u64,
}

#[derive(Clone, Debug)]
pub struct ReportMeter {
    ring: [f64; WINDOW],
    used: usize,
    next: usize,
    last: Option<Instant>,
    gaps: u64,
}

impl Default for ReportMeter {
    fn default() -> Self {
        Self {
            ring: [0.; WINDOW],
            used: 0,
            next: 0,
            last: None,
            gaps: 0,
        }
    }
}

impl ReportMeter {
    /// O(1), no allocations/locks. Call on a successful fresh input read, not on a UI timer.
    pub fn record(&mut self, now: Instant) {
        if let Some(last) = self.last {
            let Some(dt) = now.checked_duration_since(last) else {
                return;
            };
            if dt >= BREAK {
                self.used = 0;
                self.next = 0;
                self.gaps = self.gaps.saturating_add(1);
            } else {
                self.ring[self.next] = dt.as_secs_f64() * 1000.;
                self.next = (self.next + 1) % WINDOW;
                self.used = (self.used + 1).min(WINDOW);
            }
        }
        self.last = Some(now);
    }

    /// O(window) outside the input hot path; render at telemetry cadence (~2-4 Hz).
    pub fn snapshot(&self, now: Instant) -> ReportStats {
        let age = self.last.map(|t| now.saturating_duration_since(t));
        let mut s = ReportStats {
            age_ms: age.map(|d| d.as_millis().min(u64::MAX as u128) as u64),
            gaps: self.gaps,
            ..Default::default()
        };
        if age.is_none_or(|d| d >= BREAK) {
            return s;
        }
        s.samples = self.used;
        if self.used < MIN_SAMPLES {
            return s;
        }
        let a = &self.ring[..self.used];
        let mean = a.iter().sum::<f64>() / self.used as f64;
        if mean <= 0. {
            return s;
        }
        let mut scratch = self.ring;
        let p95 = (95 * self.used).div_ceil(100) - 1;
        let (_, v, _) = scratch[..self.used].select_nth_unstable_by(p95, f64::total_cmp);
        s.mean_ms = Some(mean);
        s.hz = Some(1000. / mean);
        s.jitter_ms =
            Some((a.iter().map(|v| (v - mean).powi(2)).sum::<f64>() / self.used as f64).sqrt());
        s.p95_ms = Some(*v);
        s
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn regular_and_ring_wrap() {
        let start = Instant::now();
        let mut m = ReportMeter::default();
        for i in 0..650 {
            m.record(start + Duration::from_millis(4 * i));
        }
        let s = m.snapshot(start + Duration::from_millis(4 * 649));
        assert_eq!(s.samples, 512);
        assert_eq!(s.hz, Some(250.));
        assert_eq!(s.jitter_ms, Some(0.));
        assert_eq!(s.p95_ms, Some(4.));
    }
    #[test]
    fn gap_stale_and_warm_up() {
        let t = Instant::now();
        let mut m = ReportMeter::default();
        assert!(m.snapshot(t).age_ms.is_none());
        for i in 0..5 {
            m.record(t + Duration::from_millis(i));
        }
        assert!(m.snapshot(t + Duration::from_secs(1)).hz.is_none());
        m.record(t + Duration::from_secs(2));
        let s = m.snapshot(t + Duration::from_secs(2));
        assert_eq!(s.gaps, 1);
        assert_eq!(s.samples, 0);
        assert!(s.hz.is_none());
    }
    #[test]
    fn real_variance_and_backward_clock_guard() {
        let t = Instant::now();
        let mut m = ReportMeter::default();
        for i in [0, 2, 8, 10, 16] {
            m.record(t + Duration::from_millis(i));
        }
        m.record(t + Duration::from_millis(5));
        let s = m.snapshot(t + Duration::from_millis(17));
        assert_eq!(
            (s.hz, s.mean_ms, s.jitter_ms, s.p95_ms, s.age_ms),
            (Some(250.), Some(4.), Some(2.), Some(6.), Some(1))
        );
    }
}

/// Optional signed value from Windows' *connected* Classic Bluetooth association
/// endpoint for exactly the selected controller. Not a percentage, BLE advertisement
/// RSSI or a made-up value derived from HID jitter. Never show a stale disconnected sample.
#[derive(Default)]
pub struct ClassicSignalProbe {
    who: Option<[u8; 6]>,
    generation: u64,
    last_attempt: Option<Instant>,
    value: Option<(Instant, i32)>,
    rx: Option<std::sync::mpsc::Receiver<(u64, Option<i32>)>>,
}
impl ClassicSignalProbe {
    /// Nonblocking, no radio discovery or device opening. Pass None for USB or no live input.
    pub fn poll(&mut self, selected_bt_mac: Option<&str>) -> Option<i32> {
        let address = selected_bt_mac.and_then(parse_mac);
        let now = Instant::now();
        if self.who != address {
            self.who = address;
            self.generation = self.generation.wrapping_add(1);
            self.last_attempt = None;
            self.value = None;
        }
        if let Some(rx) = &self.rx {
            use std::sync::mpsc::TryRecvError;
            match rx.try_recv() {
                Ok((gen, v)) => {
                    self.rx = None;
                    if gen == self.generation {
                        self.value = v.map(|v| (now, v));
                    }
                }
                Err(TryRecvError::Disconnected) => {
                    self.rx = None;
                    self.value = None;
                }
                Err(TryRecvError::Empty) => {}
            }
        }
        let address = address?;
        if self.rx.is_none()
            && self
                .last_attempt
                .is_none_or(|t| now.duration_since(t) >= Duration::from_secs(15))
        {
            let (tx, rx) = std::sync::mpsc::channel();
            let gen = self.generation;
            self.last_attempt = Some(now);
            if std::thread::Builder::new()
                .name("ks-classic-link".into())
                .spawn(move || {
                    let v = classic_aep(address)
                        .and_then(|(connected, signal)| if connected { signal } else { None });
                    let _ = tx.send((gen, v));
                })
                .is_ok()
            {
                self.rx = Some(rx);
            }
        }
        self.value
            .and_then(|(at, v)| (now.duration_since(at) < Duration::from_secs(20)).then_some(v))
    }
}
fn parse_mac(s: &str) -> Option<[u8; 6]> {
    // Bare hardware MAC or its standard colon/hyphen-separated presentation; no HID IDs.
    let b = s.as_bytes();
    if b.len() != 12 && b.len() != 17 {
        return None;
    }
    let mut a = [0u8; 6];
    let digit = |n: u8| -> Option<u8> {
        Some(match n {
            b'0'..=b'9' => n - b'0',
            b'a'..=b'f' => n - b'a' + 10,
            b'A'..=b'F' => n - b'A' + 10,
            _ => return None,
        })
    };
    for (i, slot) in a.iter_mut().enumerate() {
        let j = if b.len() == 12 { 2 * i } else { 3 * i };
        *slot = (digit(b[j])? << 4) | digit(b[j + 1])?;
        if b.len() == 17 && i < 5 && (!matches!(b[j + 2], b':' | b'-') || b[j + 2] != b[2]) {
            return None;
        }
    }
    (a != [0; 6] && a != [255; 6]).then_some(a)
}

#[cfg(not(windows))]
fn classic_aep(_: [u8; 6]) -> Option<(bool, Option<i32>)> {
    None
}
#[cfg(windows)]
fn classic_aep(address: [u8; 6]) -> Option<(bool, Option<i32>)> {
    use std::{
        mem::size_of,
        ptr::{null, null_mut},
        slice,
    };
    use windows_sys::{
        core::GUID,
        Win32::{
            Devices::{DeviceQuery::*, Properties::*},
            Foundation::DEVPROPKEY,
        },
    };
    // SDK propkey.h PKEY_Devices_Aep_* and Microsoft's Bluetooth Classic protocol GUID.
    const AEP: GUID = GUID::from_u128(0xa35996ab_11cf_4935_8b61_a6761081ecdf);
    const PROTO: GUID = GUID::from_u128(0x3b2ce006_5e61_4fde_bab8_9b8aac9b26df);
    const BT: GUID = GUID::from_u128(0xe0cbf06c_cd8b_4647_bb8a_263b43f0f974);
    let eq = |a: GUID, b: GUID| {
        a.data1 == b.data1 && a.data2 == b.data2 && a.data3 == b.data3 && a.data4 == b.data4
    };
    let key = |fmtid: GUID, pid| DEVPROPCOMPKEY {
        Key: DEVPROPKEY { fmtid, pid },
        Store: DEVPROP_STORE_SYSTEM,
        LocaleName: null(),
    };
    let props = [key(PROTO, 5), key(AEP, 7), key(AEP, 6)];
    let mac = address
        .iter()
        .map(|x| format!("{x:02X}"))
        .collect::<Vec<_>>()
        .join(":");
    let mut wide = mac.encode_utf16().chain(Some(0)).collect::<Vec<_>>();
    let term = |op, prop| DEVPROP_FILTER_EXPRESSION {
        Operator: op,
        Property: prop,
    };
    let sep = |op| term(op, DEVPROPERTY::default());
    let mut bt = BT;
    let mut paired = DEVPROP_TRUE;
    let mut no_inquiry: u8 = 0;
    #[link(name = "propsys")]
    extern "system" {
        fn PSGetPropertyKeyFromName(name: *const u16, key: *mut DEVPROPKEY) -> i32;
    }
    #[link(name = "ole32")]
    extern "system" {
        fn CoInitializeEx(reserved: *mut std::ffi::c_void, flags: u32) -> i32;
        fn CoUninitialize();
    }
    let co = unsafe { CoInitializeEx(null_mut(), 0) };
    if co < 0 {
        return None;
    }
    struct Apartment;
    impl Drop for Apartment {
        fn drop(&mut self) {
            unsafe { CoUninitialize() }
        }
    }
    let _apartment = Apartment;
    let name = "System.Devices.Aep.Bluetooth.IssueInquiry"
        .encode_utf16()
        .chain(Some(0))
        .collect::<Vec<_>>();
    let mut issue = DEVPROPKEY::default();
    if unsafe { PSGetPropertyKeyFromName(name.as_ptr(), &mut issue) } < 0 {
        return None;
    }
    let issue = DEVPROPCOMPKEY {
        Key: issue,
        Store: DEVPROP_STORE_SYSTEM,
        LocaleName: null(),
    };
    let filter = [
        sep(DEVPROP_OPERATOR_AND_OPEN),
        term(
            DEVPROP_OPERATOR_EQUALS,
            DEVPROPERTY {
                CompKey: key(PROTO, 5),
                Type: DEVPROP_TYPE_GUID,
                BufferSize: size_of::<GUID>() as u32,
                Buffer: (&mut bt as *mut GUID).cast(),
            },
        ),
        sep(DEVPROP_OPERATOR_OR_OPEN),
        term(
            DEVPROP_OPERATOR_EQUALS,
            DEVPROPERTY {
                CompKey: key(AEP, 16),
                Type: DEVPROP_TYPE_BOOLEAN,
                BufferSize: 1,
                Buffer: (&mut paired as *mut u8).cast(),
            },
        ),
        term(
            DEVPROP_OPERATOR_EQUALS,
            DEVPROPERTY {
                CompKey: issue,
                Type: DEVPROP_TYPE_BOOLEAN,
                BufferSize: 1,
                Buffer: (&mut no_inquiry as *mut u8).cast(),
            },
        ),
        sep(DEVPROP_OPERATOR_OR_CLOSE),
        term(
            DEVPROP_OPERATOR_EQUALS_IGNORE_CASE,
            DEVPROPERTY {
                CompKey: key(AEP, 12),
                Type: DEVPROP_TYPE_STRING,
                BufferSize: (wide.len() * 2) as u32,
                Buffer: wide.as_mut_ptr().cast(),
            },
        ),
        sep(DEVPROP_OPERATOR_AND_CLOSE),
    ];
    let mut count = 0;
    let mut objects = null_mut();
    // Single exact read from the OS property store; not a device scan or connection request.
    let hr = unsafe {
        DevGetObjects(
            DevObjectTypeAEP,
            0,
            props.len() as u32,
            props.as_ptr(),
            filter.len() as u32,
            filter.as_ptr(),
            &mut count,
            &mut objects,
        )
    };
    if hr < 0 || objects.is_null() {
        return None;
    }
    struct Free(u32, *mut DEV_OBJECT);
    impl Drop for Free {
        fn drop(&mut self) {
            unsafe {
                DevFreeObjects(self.0, self.1);
            }
        }
    }
    let _free = Free(count, objects);
    if count == 0 || count > 32 {
        return None;
    }
    let mut only = None;
    for obj in unsafe { slice::from_raw_parts(objects, count as usize) } {
        if obj.pProperties.is_null() || obj.cPropertyCount > 16 {
            continue;
        }
        let mut bt = false;
        let mut connected = None;
        let mut signal = None;
        for p in unsafe { slice::from_raw_parts(obj.pProperties, obj.cPropertyCount as usize) } {
            if p.Buffer.is_null() {
                continue;
            }
            let k = p.CompKey.Key;
            if eq(k.fmtid, PROTO)
                && k.pid == 5
                && p.Type == DEVPROP_TYPE_GUID
                && p.BufferSize == size_of::<GUID>() as u32
            {
                bt = eq(unsafe { p.Buffer.cast::<GUID>().read_unaligned() }, BT);
            } else if eq(k.fmtid, AEP)
                && k.pid == 7
                && p.Type == DEVPROP_TYPE_BOOLEAN
                && p.BufferSize == 1
            {
                connected = Some(unsafe { *p.Buffer.cast::<u8>() } != 0);
            } else if eq(k.fmtid, AEP)
                && k.pid == 6
                && p.Type == DEVPROP_TYPE_INT32
                && p.BufferSize == 4
            {
                signal = Some(unsafe { p.Buffer.cast::<i32>().read_unaligned() });
            }
        }
        if bt {
            let sample = (connected?, signal);
            if only.is_some() {
                return None;
            } // Two host radios reporting the same address: ambiguous.
            only = Some(sample);
        }
    }
    only
}

#[cfg(test)]
mod link_tests {
    use super::*;
    #[test]
    fn matches_only_hardware_addr() {
        assert_eq!(parse_mac("a1:B2:c3:D4:E5:f6"), parse_mac("A1B2C3D4E5F6"));
        assert!(parse_mac("00:00:00:00:00:00").is_none());
        assert!(parse_mac("FFFFFFFFFFFF").is_none());
        assert!(parse_mac("AA-BB:CC-DD-EE-FF").is_none());
        assert!(parse_mac("BT#1234567890AB").is_none());
    }
    #[test]
    fn never_reuse_previous_source() {
        let mut p = ClassicSignalProbe {
            who: Some([9; 6]),
            value: Some((Instant::now(), -21)),
            ..Default::default()
        };
        assert_eq!(p.poll(None), None);
        assert!(p.value.is_none());
    }
    #[cfg(windows)]
    #[test]
    #[ignore = "Read-only optional live controller AEP property; address provided explicitly in test environment."]
    fn native_aep_selected_only() {
        let a = parse_mac(&std::env::var("KS_TEST_AEP_MAC").unwrap()).unwrap();
        let (connected, signal) = classic_aep(a).expect("exact Classic endpoint expected");
        println!(
            "selected Classic endpoint: connected={connected}, signal_property_present={}",
            signal.is_some()
        );
    }
}
