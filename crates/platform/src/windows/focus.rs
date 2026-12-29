//! Foreground-window bookkeeping.
//!
//! The overlay has to give focus back to the app the user was typing in
//! before it sends Ctrl+V, exactly like the built-in Win+V panel does.

use windows_sys::Win32::Foundation::{CloseHandle, HWND};
use windows_sys::Win32::System::Threading::{
    OpenProcess, QueryFullProcessImageNameW, PROCESS_NAME_WIN32, PROCESS_QUERY_LIMITED_INFORMATION,
};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    GetForegroundWindow, GetWindowThreadProcessId, IsWindow, SetForegroundWindow,
};

/// An opaque window handle that is safe to store and send between threads.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct WindowHandle(isize);

impl WindowHandle {
    fn hwnd(self) -> HWND {
        self.0 as HWND
    }

    /// Wrap a raw `HWND` value (e.g. from Tauri's `window.hwnd()`).
    pub fn from_raw(raw: isize) -> Self {
        Self(raw)
    }
}

/// The window that currently has keyboard focus, if any.
pub fn foreground_window() -> Option<WindowHandle> {
    // SAFETY: no preconditions.
    let hwnd = unsafe { GetForegroundWindow() };
    (!hwnd.is_null()).then_some(WindowHandle(hwnd as isize))
}

/// Give keyboard focus back to `window`. Returns false when the window no
/// longer exists or Windows refused (we are not the foreground process).
pub fn restore_foreground(window: WindowHandle) -> bool {
    // SAFETY: IsWindow validates the handle before it is used.
    unsafe { IsWindow(window.hwnd()) != 0 && SetForegroundWindow(window.hwnd()) != 0 }
}

/// Process id owning `window`.
pub fn window_process_id(window: WindowHandle) -> Option<u32> {
    let mut pid = 0u32;
    // SAFETY: `pid` is a valid out pointer.
    let thread = unsafe { GetWindowThreadProcessId(window.hwnd(), &mut pid) };
    (thread != 0 && pid != 0).then_some(pid)
}

/// Lower-cased executable name (`chrome.exe`) of the app in the foreground.
/// Used as the "source app" of a copy and for the capture blacklist.
pub fn foreground_app_name() -> Option<String> {
    let pid = window_process_id(foreground_window()?)?;
    // SAFETY: the handle is checked for null and closed below; the buffer
    // length passed matches the buffer.
    unsafe {
        let process = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid);
        if process.is_null() {
            return None;
        }
        let mut buf = [0u16; 1024];
        let mut len = buf.len() as u32;
        let ok =
            QueryFullProcessImageNameW(process, PROCESS_NAME_WIN32, buf.as_mut_ptr(), &mut len);
        CloseHandle(process);
        if ok == 0 || len == 0 {
            return None;
        }
        let path = String::from_utf16_lossy(&buf[..len as usize]);
        path.rsplit(['\\', '/'])
            .next()
            .map(|name| name.to_lowercase())
            .filter(|name| !name.is_empty())
    }
}
