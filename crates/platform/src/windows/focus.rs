//! Foreground-window bookkeeping.
//!
//! The overlay has to give focus back to the app the user was typing in
//! before it sends Ctrl+V, exactly like the built-in Win+V panel does.

use windows_sys::Win32::Foundation::{CloseHandle, HWND, POINT, RECT};
use windows_sys::Win32::Graphics::Gdi::{
    ClientToScreen, GetMonitorInfoW, MonitorFromRect, MONITORINFO, MONITOR_DEFAULTTONEAREST,
};
use windows_sys::Win32::System::Threading::{
    AttachThreadInput, GetCurrentThreadId, OpenProcess, QueryFullProcessImageNameW,
    PROCESS_NAME_WIN32, PROCESS_QUERY_LIMITED_INFORMATION,
};
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{
    GetAsyncKeyState, KEYEVENTF_KEYUP, VK_LWIN, VK_RWIN,
};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    BringWindowToTop, GetClassNameW, GetClientRect, GetForegroundWindow, GetWindowRect,
    GetWindowThreadProcessId, IsWindow, IsWindowVisible, SetForegroundWindow, SetWindowPos,
    ShowWindow, HWND_TOPMOST, SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOSIZE, SWP_SHOWWINDOW,
    SW_SHOWNOACTIVATE,
};

use crate::placement::Rect;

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

    /// The raw `HWND` value.
    pub fn raw(self) -> isize {
        self.0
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
    window_app_name(foreground_window()?)
}

/// Lower-cased executable name of the process that owns `window`.
pub fn window_app_name(window: WindowHandle) -> Option<String> {
    let pid = window_process_id(window)?;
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

/// Window class name of `window` (`Shell_TrayWnd`, `Windows.UI.Core.CoreWindow`…).
fn window_class(window: WindowHandle) -> Option<String> {
    let mut buf = [0u16; 256];
    // SAFETY: the buffer length passed matches the buffer.
    let len = unsafe { GetClassNameW(window.hwnd(), buf.as_mut_ptr(), buf.len() as i32) };
    (len > 0).then(|| String::from_utf16_lossy(&buf[..len as usize]))
}

/// Processes that host the shell's own pop-ups: Start, Search, the
/// notification centre and quick settings.
const SHELL_HOSTS: &[&str] = &[
    "searchhost.exe",              // Windows 11 Search
    "searchapp.exe",               // Windows 10 Search
    "searchui.exe",                // Windows 10 (Cortana era) Search
    "startmenuexperiencehost.exe", // Start
    "shellexperiencehost.exe",     // notification centre, calendar, network…
    "shellhost.exe",               // Windows 11 quick settings
];

fn is_taskbar(window: WindowHandle) -> bool {
    window_class(window)
        .is_some_and(|class| class == "Shell_TrayWnd" || class == "Shell_SecondaryTrayWnd")
}

/// True when `window` is one of the shell's pop-ups (Start, Search,
/// notification centre…).
///
/// Those pop-ups live in a z-order band *above* every application window,
/// "always on top" ones included, so the overlay cannot be drawn over them;
/// they have to be closed instead.
pub fn is_shell_popup(window: WindowHandle) -> bool {
    window_app_name(window).is_some_and(|name| SHELL_HOSTS.contains(&name.as_str()))
}

/// True when `window` belongs to the shell (taskbar or a shell pop-up): not
/// a place a clipboard item can be pasted back into after the overlay closes.
pub fn is_shell_surface(window: WindowHandle) -> bool {
    is_taskbar(window) || is_shell_popup(window)
}

/// True while either Windows key is physically held down.
pub fn win_key_down() -> bool {
    // SAFETY: no preconditions. The high bit (sign) is set while the key is down.
    unsafe { GetAsyncKeyState(VK_LWIN as i32) < 0 || GetAsyncKeyState(VK_RWIN as i32) < 0 }
}

/// Close the shell pop-up (Start, Search…) that has the keyboard focus, the
/// way the user would: with Escape. Returns true when one was found.
///
/// Call only after the Windows key has been released — Win+Esc is a
/// different shortcut.
pub fn dismiss_shell_popup() -> bool {
    let Some(foreground) = foreground_window() else {
        return false;
    };
    if !is_shell_popup(foreground) {
        return false;
    }
    const VK_ESCAPE: u16 = 0x1B;
    let events = [
        super::input::key_event(VK_ESCAPE, 0, 0),
        super::input::key_event(VK_ESCAPE, 0, KEYEVENTF_KEYUP),
    ];
    super::input::send(&events).is_ok()
}

/// Put `window` on top of every other application window and make it the
/// foreground window. Returns true when it ended up in the foreground.
///
/// `SetForegroundWindow` alone is refused whenever another process owns the
/// foreground — the normal case, since the overlay is opened from a keyboard
/// hook while the user works in another app. Attaching to the foreground
/// thread's input queue for the duration of the call lifts that lock.
/// Re-inserting the window at the top of the topmost band keeps it above
/// any always-on-top window that was raised after it.
///
/// Call it on the thread that owns `window` (the UI thread).
pub fn bring_to_front(window: WindowHandle) -> bool {
    let hwnd = window.hwnd();
    // SAFETY: the handle is validated with IsWindow first; every other call
    // takes plain values or a null out pointer, which these APIs accept.
    unsafe {
        if IsWindow(hwnd) == 0 {
            return false;
        }
        SetWindowPos(
            hwnd,
            HWND_TOPMOST,
            0,
            0,
            0,
            0,
            SWP_NOMOVE | SWP_NOSIZE | SWP_SHOWWINDOW,
        );
        let foreground = GetForegroundWindow();
        if foreground == hwnd {
            return true;
        }
        let ours = GetCurrentThreadId();
        let theirs = if foreground.is_null() {
            0
        } else {
            GetWindowThreadProcessId(foreground, std::ptr::null_mut())
        };
        let attached = theirs != 0 && theirs != ours && AttachThreadInput(ours, theirs, 1) != 0;
        BringWindowToTop(hwnd);
        SetForegroundWindow(hwnd);
        if attached {
            AttachThreadInput(ours, theirs, 0);
        }
        GetForegroundWindow() == hwnd
    }
}

fn rect(r: RECT) -> Rect {
    Rect {
        left: r.left,
        top: r.top,
        right: r.right,
        bottom: r.bottom,
    }
}

/// Screen rectangle of `window`, in physical pixels.
pub fn window_rect(window: WindowHandle) -> Option<Rect> {
    let mut r: RECT = unsafe { std::mem::zeroed() };
    // SAFETY: `r` is a valid out pointer; an invalid handle makes the call fail.
    (unsafe { GetWindowRect(window.hwnd(), &mut r) } != 0).then(|| rect(r))
}

/// Screen rectangle of the client area of `window` (the web view, without
/// any shadow or border), in physical pixels. Hidden windows yield `None`.
pub fn client_rect_on_screen(window: WindowHandle) -> Option<Rect> {
    let hwnd = window.hwnd();
    let mut r: RECT = unsafe { std::mem::zeroed() };
    let mut origin = POINT { x: 0, y: 0 };
    // SAFETY: valid out pointers; the calls fail cleanly on a bad handle.
    unsafe {
        if IsWindowVisible(hwnd) == 0
            || GetClientRect(hwnd, &mut r) == 0
            || ClientToScreen(hwnd, &mut origin) == 0
        {
            return None;
        }
    }
    Some(Rect {
        left: origin.x,
        top: origin.y,
        right: origin.x + r.right,
        bottom: origin.y + r.bottom,
    })
}

/// Work area (monitor minus taskbar) of the monitor that holds most of `area`.
pub fn work_area(area: Rect) -> Option<Rect> {
    let r = RECT {
        left: area.left,
        top: area.top,
        right: area.right,
        bottom: area.bottom,
    };
    // SAFETY: `info.cbSize` is set as the API requires; the monitor handle
    // comes straight from MonitorFromRect.
    unsafe {
        let monitor = MonitorFromRect(&r, MONITOR_DEFAULTTONEAREST);
        let mut info: MONITORINFO = std::mem::zeroed();
        info.cbSize = std::mem::size_of::<MONITORINFO>() as u32;
        (GetMonitorInfoW(monitor, &mut info) != 0).then(|| rect(info.rcWork))
    }
}

/// Show `window` at the top of the always-on-top band *without* activating
/// it: the foreground window (and its keyboard focus) stays where it is.
///
/// Used for the overlay over the taskbar Search: Search closes as soon as it
/// loses the foreground, taking the search box the user wants to paste into
/// with it. The window should also carry `WS_EX_NOACTIVATE` (Tauri's
/// `set_focusable(false)`) so that nothing activates it later.
///
/// Call it on the thread that owns `window` (the UI thread).
pub fn show_without_activating(window: WindowHandle) -> bool {
    let hwnd = window.hwnd();
    // SAFETY: the handle is validated first; the other calls take plain values.
    unsafe {
        if IsWindow(hwnd) == 0 {
            return false;
        }
        ShowWindow(hwnd, SW_SHOWNOACTIVATE);
        SetWindowPos(
            hwnd,
            HWND_TOPMOST,
            0,
            0,
            0,
            0,
            SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE | SWP_SHOWWINDOW,
        ) != 0
    }
}
