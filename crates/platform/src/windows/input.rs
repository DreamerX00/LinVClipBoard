use crate::error::PlatformError;
use crate::traits::InputSimulator;
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{
    GetAsyncKeyState, SendInput, INPUT, INPUT_0, INPUT_KEYBOARD, KEYBDINPUT, KEYEVENTF_KEYUP,
    KEYEVENTF_UNICODE, VK_CONTROL, VK_LCONTROL, VK_LMENU, VK_LSHIFT, VK_LWIN, VK_RCONTROL,
    VK_RMENU, VK_RSHIFT, VK_RWIN,
};

/// The virtual-key code of the `V` key. Virtual keys are layout independent,
/// so Ctrl+V pastes on Cyrillic, Greek, Arabic… layouts too — sending the
/// *character* `v` does not, because those layouts have no `v` key.
const VK_V: u16 = 0x56;

/// Marker in `dwExtraInfo` of every event this module injects, so the Win+V
/// keyboard hook can recognise (and ignore) our own keystrokes.
pub const INJECTED_MARKER: usize = 0x4C56_4342; // "LVCB"

/// Keyboard input via `SendInput`.
pub struct WindowsInputSimulator;

impl Default for WindowsInputSimulator {
    fn default() -> Self {
        Self::new()
    }
}

impl WindowsInputSimulator {
    pub fn new() -> Self {
        Self
    }
}

pub(crate) fn key_event(vk: u16, scan: u16, flags: u32) -> INPUT {
    INPUT {
        r#type: INPUT_KEYBOARD,
        Anonymous: INPUT_0 {
            ki: KEYBDINPUT {
                wVk: vk,
                wScan: scan,
                dwFlags: flags,
                time: 0,
                dwExtraInfo: INJECTED_MARKER,
            },
        },
    }
}

/// Inject `events` as one uninterrupted batch.
pub(crate) fn send(events: &[INPUT]) -> Result<(), PlatformError> {
    if events.is_empty() {
        return Ok(());
    }
    // SAFETY: `events` is a valid slice of INPUT structs and the size argument
    // matches the struct we pass.
    let sent = unsafe {
        SendInput(
            events.len() as u32,
            events.as_ptr(),
            std::mem::size_of::<INPUT>() as i32,
        )
    };
    if sent as usize == events.len() {
        Ok(())
    } else {
        // 0 means the input was blocked — typically UIPI: the focused window
        // belongs to an elevated process and we are not elevated.
        Err(PlatformError::Input(format!(
            "SendInput injected {} of {} events ({})",
            sent,
            events.len(),
            std::io::Error::last_os_error()
        )))
    }
}

fn is_down(vk: u16) -> bool {
    // SAFETY: plain query of the asynchronous key state.
    (unsafe { GetAsyncKeyState(vk as i32) } as u16 & 0x8000) != 0
}

/// Key-up events for every modifier that is physically held right now. A
/// held Shift/Alt/Win would otherwise turn our Ctrl+V into Ctrl+Shift+V
/// ("paste as plain text" in many apps) or a Win shortcut.
fn release_held_modifiers() -> Vec<INPUT> {
    [
        VK_LSHIFT,
        VK_RSHIFT,
        VK_LMENU,
        VK_RMENU,
        VK_LWIN,
        VK_RWIN,
        VK_LCONTROL,
        VK_RCONTROL,
    ]
    .into_iter()
    .filter(|vk| is_down(*vk))
    .map(|vk| key_event(vk, 0, KEYEVENTF_KEYUP))
    .collect()
}

impl InputSimulator for WindowsInputSimulator {
    fn type_text(&self, text: &str) -> Result<(), PlatformError> {
        let mut events = release_held_modifiers();
        // KEYEVENTF_UNICODE delivers UTF-16 code units directly (surrogate
        // pairs included), independent of the active keyboard layout.
        for unit in text.encode_utf16() {
            events.push(key_event(0, unit, KEYEVENTF_UNICODE));
            events.push(key_event(0, unit, KEYEVENTF_UNICODE | KEYEVENTF_KEYUP));
        }
        // Long texts go out in chunks so a single huge batch cannot overflow
        // the target's input queue.
        for chunk in events.chunks(256) {
            send(chunk)?;
            if events.len() > 256 {
                std::thread::sleep(std::time::Duration::from_millis(5));
            }
        }
        Ok(())
    }

    fn simulate_paste_shortcut(&self) -> Result<(), PlatformError> {
        let mut events = release_held_modifiers();
        events.push(key_event(VK_CONTROL, 0, 0));
        events.push(key_event(VK_V, 0, 0));
        events.push(key_event(VK_V, 0, KEYEVENTF_KEYUP));
        events.push(key_event(VK_CONTROL, 0, KEYEVENTF_KEYUP));
        send(&events)
    }
}
