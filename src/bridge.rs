use serde_json::{json, Value};
use std::{mem::zeroed, path::PathBuf, ptr::null};
use windows_sys::Win32::System::{Pipes::CallNamedPipeW, Services::*};
pub const RELEASE: &str = "https://github.com/hurryman2212/vds/releases/latest";
fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(Some(0)).collect()
}
pub fn ctl() -> PathBuf {
    PathBuf::from(r"C:\Program Files\vDS\vdsctl.exe")
}
pub fn service(name: &str) -> u32 {
    unsafe {
        let m = OpenSCManagerW(null(), null(), SC_MANAGER_CONNECT);
        if m.is_null() {
            return 0;
        }
        let h = OpenServiceW(m, wide(name).as_ptr(), SERVICE_QUERY_STATUS);
        CloseServiceHandle(m);
        if h.is_null() {
            return 0;
        }
        let mut status: SERVICE_STATUS = zeroed();
        QueryServiceStatus(h, &mut status);
        CloseServiceHandle(h);
        status.dwCurrentState
    }
}
pub fn address(s: &str) -> bool {
    s.len() == 17
        && s.bytes().enumerate().all(|(i, x)| {
            if i % 3 == 2 {
                x == b':'
            } else {
                x.is_ascii_hexdigit()
            }
        })
}
fn rows(s: &str) -> Result<Vec<Value>, String> {
    let mut out = vec![];
    for line in s.lines().filter(|s| !s.trim().is_empty()) {
        let v: Value = serde_json::from_str(line).map_err(|_| "Неизвестный ответ службы vDS")?;
        if v["OK"] == false
            || v["ok"] == false
            || v["error"].as_str().is_some_and(|s| !s.is_empty())
        {
            return Err(v["error"].as_str().unwrap_or("Ошибка vDS").to_string());
        }
        out.push(v)
    }
    Ok(out)
}
fn query(v: Value) -> Result<Vec<Value>, String> {
    let s = format!("{v}\n");
    let mut buf = vec![0u8; 65536];
    let mut n = 0;
    let ok = unsafe {
        CallNamedPipeW(
            wide(r"\\.\pipe\vdsd").as_ptr(),
            s.as_ptr().cast(),
            s.len() as u32,
            buf.as_mut_ptr().cast(),
            buf.len() as u32,
            &mut n,
            1750,
        )
    };
    if ok == 0 {
        return Err(format!(
            "Нет связи с vdsd · {}",
            std::io::Error::last_os_error()
        ));
    }
    rows(&String::from_utf8_lossy(&buf[..n as usize]))
}
fn merge(mut registered: Vec<Value>, available: Vec<Value>) -> Vec<Value> {
    registered.retain(|r| r["address"].as_str().is_some_and(address));
    for v in &mut registered {
        v["registered"] = json!(true)
    }
    for a in available {
        let Some(addr) = a["address"].as_str().filter(|s| address(s)) else {
            continue;
        };
        if let Some(v) = registered.iter_mut().find(|v| {
            v["address"]
                .as_str()
                .is_some_and(|s| s.eq_ignore_ascii_case(addr))
        }) {
            v["name"] = a["name"].clone();
            v["online"] = a["online"].clone()
        } else {
            registered.push(a)
        }
    }
    registered.sort_by_key(|x| {
        (
            x["connected"] != true,
            x["registered"] != true,
            x["online"] != true,
        )
    });
    registered
}

fn saved() -> Vec<Value> {
    let db = std::fs::read_to_string(r"C:\ProgramData\vDS\vdsd.db").unwrap_or_default();
    let mut devices = merge(rows(&db).unwrap_or_default(), vec![]);
    if devices.is_empty() {
        if let Ok(m) = std::fs::read_to_string(crate::dir().join("last-pad.txt")) {
            if address(&m) {
                devices.push(json!({"address":m,"registered":false}));
            }
        }
    }
    devices
}
fn elevated(op: &str, mac: &str) -> Result<(), String> {
    use windows_sys::Win32::{Foundation::CloseHandle, System::Threading::*, UI::Shell::*};
    if !address(mac) || !matches!(op, "attach" | "detach") || !ctl().is_file() {
        return Err("Проверь установку vDS".into());
    }
    let verb = wide("runas");
    let exe = wide(ctl().to_str().unwrap());
    let params = wide(&format!("{op} {mac}"));
    unsafe {
        let mut info: SHELLEXECUTEINFOW = zeroed();
        info.cbSize = std::mem::size_of_val(&info) as u32;
        info.fMask = SEE_MASK_NOCLOSEPROCESS | SEE_MASK_FLAG_NO_UI | SEE_MASK_NOASYNC;
        info.lpVerb = verb.as_ptr();
        info.lpFile = exe.as_ptr();
        info.lpParameters = params.as_ptr();
        if ShellExecuteExW(&mut info) == 0 {
            return Err(format!("vDS · {}", std::io::Error::last_os_error()));
        }
        let mut code = 1;
        let done = WaitForSingleObject(info.hProcess, 15000) == 0
            && GetExitCodeProcess(info.hProcess, &mut code) != 0;
        CloseHandle(info.hProcess);
        if !done || code != 0 {
            return Err(format!("Команда vDS не выполнена · код {code}"));
        }
    }
    Ok(())
}
/// Local vDS service only: a failed/partial query is unknown, not an empty ownership list.
pub fn registered_addresses()->Option<Vec<String>> {
    let rows=query(json!({"command":"list"})).ok()?;
    rows.iter().filter(|v|v.get("address").is_some()).map(|v| {
        v["address"].as_str().filter(|s|address(s)).map(|a|a.replace(':',"").to_ascii_lowercase())
    }).collect()
}
pub fn run(op: &str, mac: &str) -> Result<Value, String> {
    match op {
        "attach" | "detach" if address(mac) => {
            let req = if op == "attach" {
                json!({"command":"attach","address":mac,"ports":[],"profile":"ds5"})
            } else {
                json!({"command":"detach","address":mac})
            };
            let ack = match query(req) {
                Err(e) if e.contains("os error 5") => {
                    elevated(op, mac)?;
                    vec![json!({"OK":true})]
                }
                other => other?,
            };
            if ack
                .first()
                .is_none_or(|a| a["OK"] != true && a["ok"] != true)
            {
                return Err("vDS не подтвердил изменение".into());
            }
        }
        "list" => {}
        _ => return Err("Выбери геймпад".into()),
    }
    if op != "list" {
        let _ = std::fs::write(crate::dir().join("last-pad.txt"), mac);
        if op == "detach" {
            for _ in 0..30 {
                if !crate::io::pads()
                    .iter()
                    .any(|(path, bt)| !*bt && crate::io::usbip_pad(path))
                {
                    break;
                }
                std::thread::sleep(std::time::Duration::from_millis(100));
            }
        }
    }
    let svc = service("vdsd");
    let (out, mic) = crate::audio::endpoints();
    let mut status = json!({"installed":svc!=0||ctl().exists(),"svc":svc,"bus":crate::xbox::installed(),"hidhide":service("HidHide")!=0||std::path::Path::new(r"C:\Program Files\Nefarius Software Solutions\HidHide\x64\HidHideCLI.exe").exists(),"usbip":std::path::Path::new(r"C:\Program Files\USBip\usbip.exe").exists()||service("usbip2_ude")!=0,"speaker":out,"mic":mic,"devices":[],"usb":crate::io::pads().iter().any(|p|!p.1)});
    if svc == 4 || (svc == 0 && ctl().exists()) {
        match query(json!({"command":"list"})) {
            Ok(registered) => {
                status["ready"] = json!(true);
                let available = query(json!({"command":"list-targets"})).unwrap_or_else(|e| {
                    status["problem"] = json!(e);
                    vec![]
                });
                status["devices"] = json!(merge(registered, available));
            }
            Err(e) => {
                if e.contains("os error 5") && ctl().is_file() {
                    status["admin"] = json!(true);
                    status["devices"] = json!(saved());
                    status["problem"] =
                        json!("Для изменения привязки Windows запросит подтверждение.");
                } else {
                    status["problem"] = json!(e);
                }
            }
        }
    }
    status["virtualUsb"] = json!(crate::io::pads()
        .iter()
        .any(|(path, bt)| !*bt && crate::io::usbip_pad(path)));
    Ok(status)
}
#[test]
fn replies() {
    let v = rows("{\"address\":\"01:02:03:04:05:06\",\"connected\":false}\n").unwrap();
    let l = merge(
        v,
        vec![json!({"address":"01:02:03:04:05:06","online":true})],
    );
    assert_eq!(l.len(), 1);
    assert!(l[0]["registered"] == true && l[0]["connected"] == false);
    assert!(rows("{\"OK\":false,\"error\":\"no\"}").is_err());
    assert!(!address("01:02:03:04:05:06 --profile"));
    assert!(rows("").unwrap().is_empty());
}
