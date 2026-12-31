//! Mouse and keyboard input for a window that is shown *without* focus.
//!
//! Over the taskbar Search (and Start) the overlay must not become the
//! foreground window: those pop-ups close the moment they lose it, and with
//! them the search box the user wants to paste into. So the overlay is shown
//! non-activating, and the input meant for it is taken here instead:
//!
//! * a click inside the overlay is swallowed by a low-level mouse hook and
//!   reported with its position, so the UI can perform it. Delivered as a
//!   normal window message it could activate the overlay, which closes Search.
//! * the navigation keys (↑ ↓ Page Up/Down, Enter, Escape) are swallowed by a
//!   low-level keyboard hook and reported. Everything else — typing included —
//!   still goes to the search box, which keeps the keyboard focus.
//! * a click anywhere else is reported (and passed on), so the overlay can
//!   close like any pop-up does.
//!
//! Mouse movement and the wheel are left alone: Windows already delivers
//! them to the window under the pointer, focused or not, so hover effects
//! and scrolling work as usual.

use std::sync::atomic::{AtomicIsize, AtomicU32, Ordering};
use std::sync::{Mutex, OnceLock};

use windows_sys::Win32::Foundation::{LPARAM, LRESULT, WPARAM};
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
use windows_sys::Win32::System::Threading::GetCurrentThreadId;
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{
    GetAsyncKeyState, VK_CONTROL, VK_DOWN, VK_ESCAPE, VK_LWIN, VK_MENU, VK_NEXT, VK_PRIOR,
    VK_RETURN, VK_RWIN, VK_UP,
};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    CallNextHookEx, GetMessageW, PostThreadMessageW, SetWindowsHookExW, UnhookWindowsHookEx,
    HC_ACTION, KBDLLHOOKSTRUCT, MSG, MSLLHOOKSTRUCT, WH_KEYBOARD_LL, WH_MOUSE_LL, WM_KEYDOWN,
    WM_KEYUP, WM_LBUTTONDOWN, WM_LBUTTONUP, WM_MBUTTONDOWN, WM_MBUTTONUP, WM_QUIT, WM_RBUTTONDOWN,
    WM_RBUTTONUP, WM_SYSKEYDOWN, WM_SYSKEYUP, WM_XBUTTONDOWN, WM_XBUTTONUP,
};

use super::focus::{client_rect_on_screen, WindowHandle};
use super::input::INJECTED_MARKER;
use crate::error::PlatformError;

/// Input for the overlay, reported from the hook thread.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PassiveEvent {
    /// Left click at `(x, y)` physical pixels from the client area's corner.
    Click { x: i32, y: i32 },
    /// Right click at `(x, y)`, as for `Click`.
    ContextMenu { x: i32, y: i32 },
    /// A mouse button was pressed outside the overlay.
    OutsideClick,
    /// A navigation key went down (repeats included). The name is the DOM
    /// `KeyboardEvent.key` value: `ArrowUp`, `ArrowDown`, `PageUp`,
    /// `PageDown`, `Enter` or `Escape`.
    Key(&'static str),
}

type Callback = Box<dyn Fn(PassiveEvent) + Send + 'static>;

// Hook procedures are plain functions, so their state lives in statics.
// Only one `PassiveInput` exists at a time.
static TARGET: AtomicIsize = AtomicIsize::new(0);
/// Mouse buttons (bit per button) pressed inside the overlay whose release
/// must be swallowed too.
static BUTTONS_INSIDE: AtomicU32 = AtomicU32::new(0);
/// Navigation keys (bit per key, see `key_bit`) whose key-down was swallowed.
static KEYS_SWALLOWED: AtomicU32 = AtomicU32::new(0);
static CALLBACK: OnceLock<Mutex<Option<Callback>>> = OnceLock::new();

fn callback_slot() -> &'static Mutex<Option<Callback>> {
    CALLBACK.get_or_init(|| Mutex::new(None))
}

fn emit(event: PassiveEvent) {
    // `try_lock`: a hook procedure must never block.
    if let Ok(slot) = callback_slot().try_lock() {
        if let Some(callback) = slot.as_ref() {
            callback(event);
        }
    }
}

/// Installed hooks. Dropping the value removes them.
pub struct PassiveInput {
    thread_id: u32,
    thread: Option<std::thread::JoinHandle<()>>,
}

impl PassiveInput {
    /// Start routing input for `window` to `on_event`, which runs on the hook
    /// thread and must return immediately (Windows drops hooks that stall).
    pub fn install<F>(window: WindowHandle, on_event: F) -> Result<Self, PlatformError>
    where
        F: Fn(PassiveEvent) + Send + 'static,
    {
        *callback_slot().lock().unwrap_or_else(|e| e.into_inner()) = Some(Box::new(on_event));
        TARGET.store(window.raw(), Ordering::SeqCst);
        BUTTONS_INSIDE.store(0, Ordering::SeqCst);
        KEYS_SWALLOWED.store(0, Ordering::SeqCst);

        let (ready_tx, ready_rx) = std::sync::mpsc::sync_channel::<Result<u32, String>>(1);
        let thread = std::thread::Builder::new()
            .name("win-passive-input".to_string())
            .spawn(move || {
                // SAFETY: standard hook installation with procedures that live
                // for the whole program; both hooks are removed below.
                let (mouse, keyboard) = unsafe {
                    let module = GetModuleHandleW(std::ptr::null());
                    (
                        SetWindowsHookExW(WH_MOUSE_LL, Some(mouse_proc), module, 0),
                        SetWindowsHookExW(WH_KEYBOARD_LL, Some(keyboard_proc), module, 0),
                    )
                };
                if mouse.is_null() || keyboard.is_null() {
                    let error = std::io::Error::last_os_error().to_string();
                    // SAFETY: only hooks that were installed are removed.
                    unsafe {
                        if !mouse.is_null() {
                            UnhookWindowsHookEx(mouse);
                        }
                        if !keyboard.is_null() {
                            UnhookWindowsHookEx(keyboard);
                        }
                    }
                    let _ = ready_tx.send(Err(error));
                    return;
                }
                // SAFETY: no preconditions.
                let _ = ready_tx.send(Ok(unsafe { GetCurrentThreadId() }));

                // Hook callbacks are delivered through this thread's message loop.
                // SAFETY: MSG is plain data; GetMessageW fills it.
                let mut msg: MSG = unsafe { std::mem::zeroed() };
                while unsafe { GetMessageW(&mut msg, std::ptr::null_mut(), 0, 0) } > 0 {}
                // SAFETY: both handles came from SetWindowsHookExW above.
                unsafe {
                    UnhookWindowsHookEx(mouse);
                    UnhookWindowsHookEx(keyboard);
                }
            })
            .map_err(|e| PlatformError::Shortcut(format!("spawn input hook thread: {e}")))?;

        match ready_rx.recv() {
            Ok(Ok(thread_id)) => Ok(Self {
                thread_id,
                thread: Some(thread),
            }),
            Ok(Err(e)) => {
                Self::reset();
                Err(PlatformError::Shortcut(format!(
                    "could not install the input hooks: {e}"
                )))
            }
            Err(_) => {
                Self::reset();
                Err(PlatformError::Shortcut(
                    "input hook thread exited early".to_string(),
                ))
            }
        }
    }

    fn reset() {
        TARGET.store(0, Ordering::SeqCst);
        *callback_slot().lock().unwrap_or_else(|e| e.into_inner()) = None;
    }
}

impl Drop for PassiveInput {
    fn drop(&mut self) {
        TARGET.store(0, Ordering::SeqCst);
        // SAFETY: posting a thread message has no memory-safety preconditions.
        unsafe { PostThreadMessageW(self.thread_id, WM_QUIT, 0, 0) };
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
        *callback_slot().lock().unwrap_or_else(|e| e.into_inner()) = None;
    }
}

fn target() -> Option<WindowHandle> {
    match TARGET.load(Ordering::SeqCst) {
        0 => None,
        raw => Some(WindowHandle::from_raw(raw)),
    }
}

/// Which button a mouse message is about (bit index), and whether it is a
/// press.
fn button(message: u32) -> Option<(u32, bool)> {
    Some(match message {
        WM_LBUTTONDOWN => (0, true),
        WM_LBUTTONUP => (0, false),
        WM_RBUTTONDOWN => (1, true),
        WM_RBUTTONUP => (1, false),
        WM_MBUTTONDOWN => (2, true),
        WM_MBUTTONUP => (2, false),
        WM_XBUTTONDOWN => (3, true),
        WM_XBUTTONUP => (3, false),
        _ => return None,
    })
}

unsafe extern "system" fn mouse_proc(code: i32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    if code == HC_ACTION as i32 {
        if let (Some((bit, pressed)), Some(window)) = (button(wparam as u32), target()) {
            // SAFETY: for WH_MOUSE_LL with HC_ACTION, lparam points to a
            // MSLLHOOKSTRUCT valid for the duration of this call.
            let event = &*(lparam as *const MSLLHOOKSTRUCT);
            let (px, py) = (event.pt.x, event.pt.y);
            let area = client_rect_on_screen(window);
            let inside =
                area.is_some_and(|r| px >= r.left && px < r.right && py >= r.top && py < r.bottom);
            let mask = 1u32 << bit;

            if pressed {
                if inside {
                    BUTTONS_INSIDE.fetch_or(mask, Ordering::SeqCst);
                    return 1;
                }
                emit(PassiveEvent::OutsideClick);
            } else if BUTTONS_INSIDE.fetch_and(!mask, Ordering::SeqCst) & mask != 0 {
                // The press was ours, so the release is too — wherever it is.
                if let (true, Some(r)) = (inside, area) {
                    let (x, y) = (px - r.left, py - r.top);
                    match bit {
                        0 => emit(PassiveEvent::Click { x, y }),
                        1 => emit(PassiveEvent::ContextMenu { x, y }),
                        _ => {}
                    }
                }
                return 1;
            }
        }
    }
    CallNextHookEx(std::ptr::null_mut(), code, wparam, lparam)
}

/// DOM name and bit index of the keys the overlay takes over.
fn navigation_key(vk: u32) -> Option<(&'static str, u32)> {
    Some(match vk as u16 {
        VK_UP => ("ArrowUp", 0),
        VK_DOWN => ("ArrowDown", 1),
        VK_PRIOR => ("PageUp", 2),
        VK_NEXT => ("PageDown", 3),
        VK_RETURN => ("Enter", 4),
        VK_ESCAPE => ("Escape", 5),
        _ => return None,
    })
}

fn held(vk: u16) -> bool {
    // SAFETY: plain query; the sign bit is set while the key is down.
    unsafe { GetAsyncKeyState(vk as i32) < 0 }
}

unsafe extern "system" fn keyboard_proc(code: i32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    if code == HC_ACTION as i32 && target().is_some() {
        // SAFETY: for WH_KEYBOARD_LL with HC_ACTION, lparam points to a
        // KBDLLHOOKSTRUCT valid for the duration of this call.
        let event = &*(lparam as *const KBDLLHOOKSTRUCT);
        if event.dwExtraInfo != INJECTED_MARKER {
            if let Some((name, bit)) = navigation_key(event.vkCode) {
                let mask = 1u32 << bit;
                let message = wparam as u32;
                if message == WM_KEYDOWN || message == WM_SYSKEYDOWN {
                    // Shortcuts with Ctrl / Alt / Win belong to whoever has focus.
                    let chord = held(VK_CONTROL) || held(VK_MENU) || held(VK_LWIN) || held(VK_RWIN);
                    if !chord {
                        KEYS_SWALLOWED.fetch_or(mask, Ordering::SeqCst);
                        emit(PassiveEvent::Key(name));
                        return 1;
                    }
                } else if (message == WM_KEYUP || message == WM_SYSKEYUP)
                    && KEYS_SWALLOWED.fetch_and(!mask, Ordering::SeqCst) & mask != 0
                {
                    return 1;
                }
            }
        }
    }
    CallNextHookEx(std::ptr::null_mut(), code, wparam, lparam)
}
