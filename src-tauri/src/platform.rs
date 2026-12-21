#[test]
fn power_and_exit() {
    let mut on = false;
    let mut edges = vec![];
    for (enabled, n) in [
        (true, 0),
        (true, 1),
        (true, 2),
        (false, 2),
        (false, 2),
        (true, 2),
        (true, 1),
        (true, 0),
    ] {
        if let Some(v) = transition(&mut on, enabled, n) {
            edges.push(v)
        }
    }
    assert_eq!(edges, [true, false, true, false]);
    assert!(needs_prompt(1, false));
    assert!(!needs_prompt(1, true));
}
use crate::actor::Service;
use std::{
    ffi::{CStr, CString, c_char},
    sync::OnceLock,
};
use tamp_shared::Request;
pub static SERVICE: OnceLock<Service> = OnceLock::new();
unsafe extern "C" {
    fn tamp_power(enabled: bool) -> bool;
    fn tamp_observe(callback: extern "C" fn());
    fn tamp_confirm() -> bool;
    fn tamp_notify(text: *const c_char);
    fn tamp_copy(text: *const c_char);
    fn tamp_reveal(text: *const c_char);
    fn tamp_pick(callback: extern "C" fn(*const c_char));
}
extern "C" fn wake() {
    if let Some(s) = SERVICE.get() {
        tauri::async_runtime::spawn(s.wake());
    }
}
extern "C" fn picked(data: *const c_char) {
    if !data.is_null() {
        if let (Some(s), Ok(paths)) = (
            SERVICE.get(),
            serde_json::from_slice(unsafe { CStr::from_ptr(data) }.to_bytes()),
        ) {
            tauri::async_runtime::spawn(s.send(Some(Request::Add(paths))));
        }
    }
}
pub fn observe() {
    unsafe { tamp_observe(wake) }
}
pub fn pick() {
    unsafe { tamp_pick(picked) }
}
pub fn confirm() -> bool {
    unsafe { tamp_confirm() }
}
pub fn notify(s: &str) {
    if let Ok(t) = CString::new(s) {
        unsafe { tamp_notify(t.as_ptr()) }
    }
}
pub fn file(text: &str, reveal: bool) {
    if let Ok(t) = CString::new(text) {
        unsafe {
            if reveal {
                tamp_reveal(t.as_ptr())
            } else {
                tamp_copy(t.as_ptr())
            }
        }
    }
}
pub fn needs_prompt(active: usize, closing: bool) -> bool {
    active > 0 && !closing
}
fn transition(on: &mut bool, enabled: bool, n: usize) -> Option<bool> {
    let next = enabled && n > 0;
    if *on == next {
        return None;
    }
    *on = next;
    Some(next)
}
#[derive(Default)]
pub struct PowerGuard(bool);
impl PowerGuard {
    pub fn reconcile(&mut self, enabled: bool, n: usize) {
        if let Some(v) = transition(&mut self.0, enabled, n) {
            if !unsafe { tamp_power(v) } {
                self.0 = !v;
                eprintln!("Could not change idle sleep assertion")
            }
        }
    }
}
impl Drop for PowerGuard {
    fn drop(&mut self) {
        self.reconcile(false, 0)
    }
}
