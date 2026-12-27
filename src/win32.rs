//! The few Windows calls the window library doesn't cover.
use std::ffi::c_void;
use std::io;
use std::ptr::null;

#[link(name = "user32")]
unsafe extern "system" {
    fn MessageBoxW(window: *const c_void, text: *const u16, title: *const u16, kind: u32) -> i32;
    fn FindWindowW(class: *const u16, title: *const u16) -> *const c_void;
    fn ShowWindow(window: *const c_void, command: i32) -> i32;
    fn SetForegroundWindow(window: *const c_void) -> i32;
}

#[link(name = "kernel32")]
unsafe extern "system" {
    fn CreateMutexW(security: *const c_void, owned: i32, name: *const u16) -> *const c_void;
}

/// Windows wants UTF-16 text that ends in a zero.
fn wide(text: &str) -> Vec<u16> {
    text.encode_utf16().chain([0]).collect()
}

/// A plain message box, for when our own window can't open.
pub fn show_error(title: &str, text: &str) {
    const ERROR_ICON: u32 = 0x10;
    let (title, text) = (wide(title), wide(text));
    // SAFETY: both strings end in a zero and outlive the call; a null window means no owner.
    unsafe { MessageBoxW(null(), text.as_ptr(), title.as_ptr(), ERROR_ICON) };
}

/// True if no other copy is running. Otherwise brings the open window to the front.
pub fn is_only_copy(title: &str) -> bool {
    const ALREADY_EXISTS: i32 = 183;
    const RESTORE: i32 = 9;
    let (name, class, title) = (wide("deadlock-fov"), wide("Window Class"), wide(title));
    // SAFETY: every string ends in a zero and outlives its call, and Windows accepts a stale window handle.
    unsafe {
        // Never closed on purpose: Windows frees the name when this copy exits, even after a crash.
        let mutex = CreateMutexW(null(), 0, name.as_ptr());
        if !mutex.is_null() && io::Error::last_os_error().raw_os_error() != Some(ALREADY_EXISTS) {
            return true;
        }
        let window = FindWindowW(class.as_ptr(), title.as_ptr()); // the class name winit gives its windows
        if !window.is_null() {
            ShowWindow(window, RESTORE);
            SetForegroundWindow(window);
        }
        false
    }
}
