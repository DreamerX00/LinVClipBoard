//! Clipboard change notification on Windows.

/// Reports clipboard changes through the system clipboard sequence number,
/// which Windows increments on every change. Reading it is a single cheap
/// call that needs neither a window nor the clipboard lock, so the monitor
/// can check it often and only open the clipboard when something changed.
pub struct ClipboardWatcher;

impl Default for ClipboardWatcher {
    fn default() -> Self {
        Self::new()
    }
}

impl ClipboardWatcher {
    pub fn new() -> Self {
        Self
    }

    /// A counter that increases whenever the clipboard changes, or `None`
    /// when the sequence number is unavailable (no access to the window
    /// station), in which case the caller polls the contents instead.
    pub fn generation(&self) -> Option<u64> {
        clipboard_win::raw::seq_num().map(|n| u64::from(n.get()))
    }

    /// Always 0: the Windows clipboard has no connection that can be lost.
    pub fn connection_epoch(&self) -> u64 {
        0
    }
}

/// True when the app that owns the clipboard asked clipboard managers not to
/// record its content. Password managers set these formats on Windows.
pub fn clipboard_is_private() -> bool {
    const MARKERS: &[&str] = &[
        "ExcludeClipboardContentFromMonitorProcessing",
        "Clipboard Viewer Ignore",
    ];
    if MARKERS.iter().any(|name| {
        clipboard_win::raw::register_format(name)
            .map(|f| clipboard_win::raw::is_format_avail(f.get()))
            .unwrap_or(false)
    }) {
        return true;
    }

    // "CanIncludeInClipboardHistory" carries a DWORD: 0 = keep out of history.
    let Some(format) = clipboard_win::raw::register_format("CanIncludeInClipboardHistory") else {
        return false;
    };
    if !clipboard_win::raw::is_format_avail(format.get()) {
        return false;
    }
    let Ok(_guard) = clipboard_win::Clipboard::new_attempts(5) else {
        return false;
    };
    let mut value = [0u8; 4];
    match clipboard_win::raw::get(format.get(), &mut value) {
        Ok(4) => u32::from_le_bytes(value) == 0,
        _ => false,
    }
}
