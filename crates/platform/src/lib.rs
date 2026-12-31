//! Platform abstraction layer: the pieces of LinVClipBoard that have to talk
//! to the OS directly (input simulation, autostart, clipboard-change
//! notification, and on Windows the Win+V keyboard hook and focus handling).

mod error;
pub mod placement;
pub mod shortcut;
mod traits;

#[cfg(unix)]
pub mod unix;

#[cfg(windows)]
pub mod windows;

pub use error::PlatformError;
pub use traits::InputSimulator;
pub use traits::ServiceManager;

#[cfg(unix)]
pub use unix::{ClipboardWatcher, UnixInputSimulator, UnixServiceManager};

#[cfg(windows)]
pub use windows::{ClipboardWatcher, WindowsInputSimulator, WindowsServiceManager};
