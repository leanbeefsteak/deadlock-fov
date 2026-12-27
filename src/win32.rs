//! The few Windows calls the window library doesn't cover.
use std::ffi::OsString;
use std::io;
use std::os::windows::ffi::OsStringExt;
use std::path::PathBuf;
use std::ptr::{null, null_mut};
use windows_sys::Win32::Foundation::{CloseHandle, ERROR_ALREADY_EXISTS, INVALID_HANDLE_VALUE};
use windows_sys::Win32::System::Diagnostics::ToolHelp::{
    CreateToolhelp32Snapshot, PROCESSENTRY32W, Process32FirstW, Process32NextW, TH32CS_SNAPPROCESS,
};
use windows_sys::Win32::System::Threading::CreateMutexW;
use windows_sys::Win32::UI::Controls::Dialogs::{
    GetOpenFileNameW, OFN_FILEMUSTEXIST, OFN_HIDEREADONLY, OFN_NOCHANGEDIR, OPENFILENAMEW,
};
use windows_sys::Win32::UI::Input::KeyboardAndMouse::GetActiveWindow;
use windows_sys::Win32::UI::WindowsAndMessaging::{
    FindWindowW, GetSystemMetrics, MB_ICONERROR, MessageBoxW, SM_CXSCREEN, SM_CYSCREEN, SW_RESTORE,
    SetForegroundWindow, ShowWindow,
};

/// Windows wants UTF-16 text that ends in a zero.
fn wide(text: &str) -> Vec<u16> {
    text.encode_utf16().chain([0]).collect()
}

fn until_zero(text: &[u16]) -> OsString {
    OsString::from_wide(text.split(|&c| c == 0).next().unwrap_or_default())
}

/// A plain message box, for when our own window can't open.
pub fn show_error(title: &str, text: &str) {
    let (title, text) = (wide(title), wide(text));
    // SAFETY: both strings end in a zero and outlive the call; a null window means no owner.
    unsafe { MessageBoxW(null_mut(), text.as_ptr(), title.as_ptr(), MB_ICONERROR) };
}

/// True if no other copy is running. Otherwise brings the open window to the front.
pub fn is_only_copy(title: &str) -> bool {
    let (name, class, title) = (wide("deadlock-fov"), wide("Window Class"), wide(title));
    // SAFETY: every string ends in a zero and outlives its call, and Windows accepts a stale window handle.
    unsafe {
        // Never closed on purpose: Windows frees the name when this copy exits, even after a crash.
        let mutex = CreateMutexW(null(), 0, name.as_ptr());
        if !mutex.is_null() && io::Error::last_os_error().raw_os_error() != Some(ERROR_ALREADY_EXISTS as i32) {
            return true;
        }
        let window = FindWindowW(class.as_ptr(), title.as_ptr()); // the class name winit gives its windows
        if !window.is_null() {
            ShowWindow(window, SW_RESTORE);
            SetForegroundWindow(window);
        }
        false
    }
}

/// Width divided by height. None if the main screen is upright, which no game is played on.
pub fn main_screen_ratio() -> Option<f64> {
    // SAFETY: only reads two numbers.
    let (width, height) = unsafe { (GetSystemMetrics(SM_CXSCREEN), GetSystemMetrics(SM_CYSCREEN)) };
    (width > height).then(|| f64::from(width) / f64::from(height))
}

/// Whether a program with this file name is running. It only reads the list of names, like Task Manager.
pub fn is_running(program: &str) -> bool {
    // SAFETY: the entry has the size it claims, and the list is closed once, after its last use.
    unsafe {
        let list = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0);
        if list == INVALID_HANDLE_VALUE {
            return false;
        }
        let mut entry = PROCESSENTRY32W {
            dwSize: size_of::<PROCESSENTRY32W>() as u32,
            ..Default::default()
        };
        let mut found = false;
        let mut more = Process32FirstW(list, &mut entry);
        while more != 0 && !found {
            found = until_zero(&entry.szExeFile).eq_ignore_ascii_case(program);
            more = Process32NextW(list, &mut entry);
        }
        CloseHandle(list);
        found
    }
}

/// The normal Windows "open file" window. None if it was cancelled.
pub fn choose_file(title: &str, file_name: &str) -> Option<PathBuf> {
    let title = wide(title);
    let filter = wide(&format!("{file_name}\0{file_name}\0")); // what it's called, what it matches, an extra zero
    let mut path = [0; 1024];
    let mut request = OPENFILENAMEW {
        lStructSize: size_of::<OPENFILENAMEW>() as u32,
        lpstrFilter: filter.as_ptr(),
        lpstrFile: path.as_mut_ptr(),
        nMaxFile: path.len() as u32,
        lpstrTitle: title.as_ptr(),
        Flags: OFN_FILEMUSTEXIST | OFN_HIDEREADONLY | OFN_NOCHANGEDIR,
        ..Default::default()
    };
    // SAFETY: every pointer in the request stays valid until the call returns.
    let chosen = unsafe {
        request.hwndOwner = GetActiveWindow(); // keeps it in front of our window
        GetOpenFileNameW(&mut request)
    };
    (chosen != 0).then(|| until_zero(&path).into())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sees_which_programs_are_running() {
        let this_test = std::env::current_exe().unwrap();
        let name = this_test.file_name().unwrap().to_str().unwrap();
        assert!(is_running(&name.to_uppercase()));
        assert!(!is_running("not-a-real-program.exe"));
    }
}
