//! A global shortcut implemented with a low-level keyboard hook.
//!
//! `RegisterHotKey` cannot be used for Win+V: the shell owns that
//! combination (clipboard history) and the registration is refused. A
//! low-level hook sees the key *before* the shell does, so it can swallow the
//! `V` and open our overlay instead — the same technique PowerToys and
//! AutoHotkey use to remap Win shortcuts. No administrator rights and no
//! system setting changes are needed, and nothing has to be undone on exit.
//!
//! Limits (inherent to hooks from a non-elevated process): while an elevated
//! (administrator) window has focus the hook is bypassed and the built-in
//! Win+V panel appears.

use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::{Mutex, OnceLock};

use windows_sys::Win32::Foundation::{LPARAM, LRESULT, WPARAM};
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
use windows_sys::Win32::System::Threading::GetCurrentThreadId;
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{
    GetAsyncKeyState, INPUT, INPUT_0, INPUT_KEYBOARD, KEYBDINPUT, KEYEVENTF_KEYUP, VK_CONTROL,
    VK_LWIN, VK_MENU, VK_RWIN, VK_SHIFT,
};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    CallNextHookEx, GetMessageW, PostThreadMessageW, SetWindowsHookExW, UnhookWindowsHookEx,
    HC_ACTION, KBDLLHOOKSTRUCT, MSG, WH_KEYBOARD_LL, WM_KEYDOWN, WM_KEYUP, WM_QUIT, WM_SYSKEYDOWN,
    WM_SYSKEYUP,
};

use super::input::{send, INJECTED_MARKER};
use crate::error::PlatformError;
use crate::shortcut::Shortcut;

const MOD_CTRL: u32 = 1;
const MOD_ALT: u32 = 2;
const MOD_SHIFT: u32 = 4;
const MOD_SUPER: u32 = 8;

/// A virtual key no keyboard produces and no application binds. Pressing it
/// while Win is held makes the shell treat the sequence as "Win + something",
/// so releasing Win afterwards does not open the Start menu.
const VK_MASK: u16 = 0xE8;

// The hook procedure is a plain `extern "system"` function, so its
// configuration lives in statics. Only one hook exists per process.
static TARGET_VK: AtomicU32 = AtomicU32::new(0);
static TARGET_MODS: AtomicU32 = AtomicU32::new(0);
/// True between the swallowed key-down and its key-up, so auto-repeat and the
/// release are swallowed as well and never reach the focused app.
static SWALLOWING: AtomicBool = AtomicBool::new(false);
static CALLBACK: OnceLock<Mutex<Option<Box<dyn Fn() + Send + 'static>>>> = OnceLock::new();

fn callback_slot() -> &'static Mutex<Option<Box<dyn Fn() + Send + 'static>>> {
    CALLBACK.get_or_init(|| Mutex::new(None))
}

/// Handle of an installed hook. Dropping it removes the hook.
pub struct HookHotkey {
    thread_id: u32,
    thread: Option<std::thread::JoinHandle<()>>,
}

impl HookHotkey {
    /// Install the hook for `shortcut`; `on_trigger` runs on the hook thread
    /// every time the shortcut is pressed and must return quickly (Windows
    /// drops hooks whose procedure stalls) — hand the work to another thread.
    pub fn install<F>(shortcut: &Shortcut, on_trigger: F) -> Result<Self, PlatformError>
    where
        F: Fn() + Send + 'static,
    {
        let mut mods = 0;
        if shortcut.ctrl {
            mods |= MOD_CTRL;
        }
        if shortcut.alt {
            mods |= MOD_ALT;
        }
        if shortcut.shift {
            mods |= MOD_SHIFT;
        }
        if shortcut.superkey {
            mods |= MOD_SUPER;
        }

        *callback_slot().lock().unwrap_or_else(|e| e.into_inner()) = Some(Box::new(on_trigger));
        TARGET_VK.store(shortcut.virtual_key(), Ordering::SeqCst);
        TARGET_MODS.store(mods, Ordering::SeqCst);
        SWALLOWING.store(false, Ordering::SeqCst);

        // The hook must be installed and pumped on one thread with a message
        // loop; hook callbacks are delivered through that loop.
        let (ready_tx, ready_rx) = std::sync::mpsc::sync_channel::<Result<u32, String>>(1);
        let thread = std::thread::Builder::new()
            .name("win-hotkey-hook".to_string())
            .spawn(move || {
                // SAFETY: standard hook installation; the procedure is a
                // valid `extern "system"` fn that lives for the whole program.
                let hook = unsafe {
                    SetWindowsHookExW(
                        WH_KEYBOARD_LL,
                        Some(keyboard_proc),
                        GetModuleHandleW(std::ptr::null()),
                        0,
                    )
                };
                if hook.is_null() {
                    let _ = ready_tx.send(Err(std::io::Error::last_os_error().to_string()));
                    return;
                }
                // SAFETY: no preconditions.
                let _ = ready_tx.send(Ok(unsafe { GetCurrentThreadId() }));

                // SAFETY: MSG is plain data; GetMessageW fills it.
                let mut msg: MSG = unsafe { std::mem::zeroed() };
                // GetMessageW returns 0 on WM_QUIT and -1 on error.
                while unsafe { GetMessageW(&mut msg, std::ptr::null_mut(), 0, 0) } > 0 {}
                // SAFETY: `hook` came from SetWindowsHookExW above.
                unsafe { UnhookWindowsHookEx(hook) };
            })
            .map_err(|e| PlatformError::Shortcut(format!("spawn hook thread: {}", e)))?;

        match ready_rx.recv() {
            Ok(Ok(thread_id)) => Ok(Self {
                thread_id,
                thread: Some(thread),
            }),
            Ok(Err(e)) => Err(PlatformError::Shortcut(format!(
                "could not install the keyboard hook: {}",
                e
            ))),
            Err(_) => Err(PlatformError::Shortcut(
                "keyboard hook thread exited early".to_string(),
            )),
        }
    }
}

impl Drop for HookHotkey {
    fn drop(&mut self) {
        TARGET_VK.store(0, Ordering::SeqCst);
        // SAFETY: posting a thread message has no memory-safety preconditions.
        unsafe { PostThreadMessageW(self.thread_id, WM_QUIT, 0, 0) };
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
        *callback_slot().lock().unwrap_or_else(|e| e.into_inner()) = None;
    }
}

fn key_down(vk: u16) -> bool {
    // SAFETY: plain query of the asynchronous key state.
    (unsafe { GetAsyncKeyState(vk as i32) } as u16 & 0x8000) != 0
}

fn current_modifiers() -> u32 {
    let mut mods = 0;
    if key_down(VK_CONTROL) {
        mods |= MOD_CTRL;
    }
    if key_down(VK_MENU) {
        mods |= MOD_ALT;
    }
    if key_down(VK_SHIFT) {
        mods |= MOD_SHIFT;
    }
    if key_down(VK_LWIN) || key_down(VK_RWIN) {
        mods |= MOD_SUPER;
    }
    mods
}

fn send_mask_key() {
    let event = |flags: u32| INPUT {
        r#type: INPUT_KEYBOARD,
        Anonymous: INPUT_0 {
            ki: KEYBDINPUT {
                wVk: VK_MASK,
                wScan: 0,
                dwFlags: flags,
                time: 0,
                dwExtraInfo: INJECTED_MARKER,
            },
        },
    };
    let _ = send(&[event(0), event(KEYEVENTF_KEYUP)]);
}

unsafe extern "system" fn keyboard_proc(code: i32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    if code == HC_ACTION as i32 {
        // SAFETY: for WH_KEYBOARD_LL with HC_ACTION, lparam points to a
        // KBDLLHOOKSTRUCT that is valid for the duration of this call.
        let event = &*(lparam as *const KBDLLHOOKSTRUCT);
        let target = TARGET_VK.load(Ordering::SeqCst);

        // Our own injected keystrokes (paste, mask key) must pass untouched.
        if target != 0 && event.vkCode == target && event.dwExtraInfo != INJECTED_MARKER {
            let message = wparam as u32;
            let is_down = message == WM_KEYDOWN || message == WM_SYSKEYDOWN;
            let is_up = message == WM_KEYUP || message == WM_SYSKEYUP;

            if is_down {
                if SWALLOWING.load(Ordering::SeqCst) {
                    return 1; // auto-repeat of a press we already handled
                }
                if current_modifiers() == TARGET_MODS.load(Ordering::SeqCst) {
                    SWALLOWING.store(true, Ordering::SeqCst);
                    if TARGET_MODS.load(Ordering::SeqCst) & MOD_SUPER != 0 {
                        send_mask_key();
                    }
                    if let Ok(slot) = callback_slot().try_lock() {
                        if let Some(callback) = slot.as_ref() {
                            callback();
                        }
                    }
                    return 1; // swallow: the shell never sees Win+V
                }
            } else if is_up && SWALLOWING.swap(false, Ordering::SeqCst) {
                return 1;
            }
        }
    }
    CallNextHookEx(std::ptr::null_mut(), code, wparam, lparam)
}
