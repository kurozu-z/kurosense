use std::{io, ptr::null};
use windows_sys::Win32::{
    Foundation::{CloseHandle, GetLastError, HANDLE, ERROR_ALREADY_EXISTS},
    System::Threading::CreateMutexW,
    UI::WindowsAndMessaging::{FindWindowW, IsIconic, IsWindowVisible, MessageBoxW, SetForegroundWindow, ShowWindow, MB_OK, MB_ICONINFORMATION, SW_RESTORE},
};

const INSTANCE_NAME: &str = "Local\\KuroSense-Desktop-Single-Instance";
fn wide(text: &str) -> Vec<u16> { text.encode_utf16().chain(Some(0)).collect() }

pub struct Instance(HANDLE);
impl Instance {
    pub fn acquire(name: &str) -> io::Result<Option<Self>> {
        let name=wide(name);
        let handle=unsafe { CreateMutexW(null(), 0, name.as_ptr()) };
        if handle.is_null() {return Err(io::Error::last_os_error());}
        let existed=unsafe {GetLastError()}==ERROR_ALREADY_EXISTS;
        if existed {unsafe {CloseHandle(handle)};Ok(None)} else {Ok(Some(Self(handle)))}
    }
    pub fn normal() -> io::Result<Option<Self>> {Self::acquire(INSTANCE_NAME)}
}
impl Drop for Instance {fn drop(&mut self){unsafe{CloseHandle(self.0)};}}

pub fn already_running(hidden_start: bool) {
    if hidden_start{return;}
    let title=wide("KuroSense");
    let window=unsafe {FindWindowW(null(),title.as_ptr())};
    if !window.is_null() && unsafe {IsWindowVisible(window)}!=0 {
        if unsafe {IsIconic(window)}!=0 {unsafe {ShowWindow(window,SW_RESTORE)};}
        if unsafe {SetForegroundWindow(window)}!=0 {return;}
    }
    let prefs=std::fs::read(crate::dir().join("profiles.json")).ok().and_then(|raw|serde_json::from_slice::<serde_json::Value>(&raw).ok());
    let ru=prefs.as_ref().and_then(|v|v["language"].as_str())==Some("ru");
    let message=wide(if ru{"KuroSense уже запущен. Откройте его из панели задач или трея Windows."}else{"KuroSense is already running. Open it from the taskbar or Windows system tray."});
    unsafe {MessageBoxW(std::ptr::null_mut(),message.as_ptr(),title.as_ptr(),MB_OK|MB_ICONINFORMATION)};
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]fn second_handle_is_rejected_and_name_reusable_when_dropped(){
        let name=format!("Local\\KuroSense-instance-test-{}",std::process::id());
        let first=Instance::acquire(&name).unwrap().expect("first lock");
        assert!(Instance::acquire(&name).unwrap().is_none());
        drop(first);
        assert!(Instance::acquire(&name).unwrap().is_some());
    }
}
