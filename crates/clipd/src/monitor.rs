//! The clipboard capture loop.

use crate::clipboard::{self, Read};
use crate::{active_app, config_snapshot, SharedClipboard, SharedConfig};
use platform::ClipboardWatcher;
use shared::config::AppConfig;
use shared::db::Database;
use shared::models::ClipboardItem;
use std::sync::Arc;
use std::time::{Duration, Instant};
use tokio_util::sync::CancellationToken;

/// How often storage limits and orphaned image files are cleaned up.
const MAINTENANCE_INTERVAL: Duration = Duration::from_secs(60);
/// After this many failed reads in a row the clipboard connection is rebuilt.
const RECONNECT_THRESHOLD: u32 = 3;
/// How long the clipboard may stay unusable while the display server is
/// demonstrably reachable before the daemon gives up and exits.
///
/// The X11 backend keeps one connection per process and cannot replace it
/// once the X server it was connected to is gone: every later handle reuses
/// the dead connection. After an X server restart the only way back is a
/// fresh process, so the daemon exits with a failure status and the service
/// manager (`Restart=always`) or the overlay's watchdog starts a new one.
///
/// Only X11 has such a connection; on Windows the connection epoch never
/// changes and this never triggers.
const POISONED_AFTER: Duration = Duration::from_secs(8);
/// Exit status for that case (`EX_TEMPFAIL`).
const EXIT_CLIPBOARD_LOST: i32 = 75;

/// Longest pause between reconnect attempts. Kept short: an attempt is
/// cheap, and whatever is copied during the pause is missed.
const MAX_RECONNECT_BACKOFF: Duration = Duration::from_secs(4);
/// Attempts to read the clipboard after a change notification. The first
/// read right after a copy can hit the source app still holding the
/// clipboard open (Windows) or not having rendered the data yet.
const CHANGE_READ_ATTEMPTS: u32 = 6;

struct Monitor {
    db: Arc<Database>,
    clipboard: SharedClipboard,
    /// Checksum of the last text / file list seen (stored or not).
    last_text: String,
    /// Checksum of the last image seen.
    last_image: String,
    consecutive_failures: u32,
}

/// What one look at the clipboard produced.
#[derive(Debug, PartialEq)]
enum Outcome {
    /// Read fine (whether or not anything new was stored).
    Ok,
    /// The clipboard could not be read at all.
    Failed,
}

/// Run until `cancel` fires. Blocking; call from a dedicated thread.
pub fn run(
    db: Arc<Database>,
    config: SharedConfig,
    clipboard: SharedClipboard,
    cancel: CancellationToken,
) {
    let watcher = ClipboardWatcher::new();
    let mut monitor = Monitor {
        db,
        clipboard,
        last_text: String::new(),
        last_image: String::new(),
        consecutive_failures: 0,
    };

    let mut seen_generation: Option<u64> = None;
    let mut change_attempts = 0u32;
    let mut tick: u64 = 0;
    let mut image_unchanged_streak: u32 = 0;
    let mut backoff = Duration::from_secs(1);
    let mut last_maintenance = Instant::now();
    let mut failing_since: Option<Instant> = None;
    // Display-server connection epoch at the last successful read.
    let mut healthy_epoch = watcher.connection_epoch();

    tracing::info!("Clipboard monitor started");

    while !cancel.is_cancelled() {
        let cfg = config_snapshot(&config);
        let interval = Duration::from_millis(cfg.daemon.poll_interval_ms.clamp(50, 5_000));
        let ticks_per = |d: Duration| (d.as_millis() / interval.as_millis().max(1)).max(1) as u64;
        tick += 1;

        let generation = watcher.generation();
        let changed = generation.is_some() && generation != seen_generation;

        // Decide what to look at on this tick.
        //  * A change notification: read everything, now.
        //  * No notifications available: poll text every tick; poll the image
        //    every tick too, but back off to every 2 s while the same image
        //    just sits there (re-reading a 4K screenshot costs real CPU).
        //  * Notifications available but nothing signalled: on X11 do a slow
        //    safety poll in case an app replaced the content without taking
        //    ownership again. Windows' sequence number never misses a change.
        let (want_text, want_image) = if changed {
            (true, true)
        } else if generation.is_none() {
            let image_due = image_unchanged_streak < 4
                || tick.is_multiple_of(ticks_per(Duration::from_secs(2)));
            (true, image_due)
        } else if cfg!(windows) {
            (false, false)
        } else {
            (
                tick.is_multiple_of(ticks_per(Duration::from_secs(2))),
                tick.is_multiple_of(ticks_per(Duration::from_secs(10))),
            )
        };

        if cfg.security.incognito {
            // Nothing is recorded, and what was copied meanwhile must not be
            // picked up later when incognito is switched off.
            seen_generation = generation;
        } else if want_text || want_image {
            let image_before = monitor.last_image.clone();
            let outcome = monitor.capture(&cfg, want_text, want_image);

            if want_image {
                if monitor.last_image == image_before {
                    image_unchanged_streak = image_unchanged_streak.saturating_add(1);
                } else {
                    image_unchanged_streak = 0;
                }
            }

            match outcome {
                Outcome::Ok => {
                    if monitor.consecutive_failures >= RECONNECT_THRESHOLD {
                        tracing::info!("Clipboard available again");
                    }
                    monitor.consecutive_failures = 0;
                    failing_since = None;
                    healthy_epoch = watcher.connection_epoch();
                    backoff = Duration::from_secs(1);
                    seen_generation = generation;
                    change_attempts = 0;
                }
                Outcome::Failed => {
                    monitor.consecutive_failures += 1;
                    let since = *failing_since.get_or_insert_with(Instant::now);
                    // The watcher reconnected since our last good read: the
                    // display server restarted underneath us.
                    if watcher.connection_epoch() != healthy_epoch
                        && since.elapsed() >= POISONED_AFTER
                    {
                        tracing::error!(
                            "The display server was restarted and the clipboard connection cannot be re-established in this process; exiting so a fresh daemon is started"
                        );
                        std::process::exit(EXIT_CLIPBOARD_LOST);
                    }
                    if changed {
                        change_attempts += 1;
                        if change_attempts >= CHANGE_READ_ATTEMPTS {
                            tracing::warn!("Giving up on unreadable clipboard content");
                            seen_generation = generation;
                            change_attempts = 0;
                        }
                    }
                    if monitor.consecutive_failures >= RECONNECT_THRESHOLD {
                        // Logged once per outage, not on every retry: the
                        // display server can be away for a long time (the
                        // user logged out, the compositor restarted).
                        if monitor.consecutive_failures == RECONNECT_THRESHOLD {
                            tracing::warn!("Clipboard unavailable; reconnecting until it is back");
                        }
                        monitor
                            .clipboard
                            .lock()
                            .unwrap_or_else(|e| e.into_inner())
                            .reset();
                        if sleep_cancellable(backoff, &cancel) {
                            break;
                        }
                        backoff = (backoff * 2).min(MAX_RECONNECT_BACKOFF);
                    }
                }
            }
        }

        if last_maintenance.elapsed() >= MAINTENANCE_INTERVAL {
            last_maintenance = Instant::now();
            if let Err(e) = monitor.db.enforce_limits(&cfg.storage) {
                tracing::error!("Limit enforcement error: {}", e);
            }
            if let Err(e) = monitor.db.cleanup_orphan_blobs(&AppConfig::blob_dir()) {
                tracing::error!("Orphan blob cleanup error: {}", e);
            }
        }

        // After a change notification, retry quickly; otherwise the normal beat.
        let pause = if change_attempts > 0 {
            Duration::from_millis(80)
        } else {
            interval
        };
        if sleep_cancellable(pause, &cancel) {
            break;
        }
    }

    tracing::info!("Clipboard monitor stopped");
}

/// Sleep for `duration`, waking early on cancellation. Returns true when
/// cancelled.
fn sleep_cancellable(duration: Duration, cancel: &CancellationToken) -> bool {
    let deadline = Instant::now() + duration;
    loop {
        if cancel.is_cancelled() {
            return true;
        }
        let left = deadline.saturating_duration_since(Instant::now());
        if left.is_zero() {
            return false;
        }
        std::thread::sleep(left.min(Duration::from_millis(100)));
    }
}

impl Monitor {
    fn capture(&mut self, cfg: &AppConfig, want_text: bool, want_image: bool) -> Outcome {
        // Apps such as password managers flag content that must not be kept.
        #[cfg(windows)]
        if platform::windows::watcher::clipboard_is_private() {
            tracing::debug!("Clipboard content is marked private; skipped");
            return Outcome::Ok;
        }

        let mut any_ok = false;
        let mut has_text_or_files = false;
        let mut new_item = None;
        let mut new_image = None;

        // Read under the lock, store after releasing it: a paste request
        // must not wait behind PNG encoding or the database.
        {
            let shared = Arc::clone(&self.clipboard);
            let mut clip = shared.lock().unwrap_or_else(|e| e.into_inner());

            if want_text {
                if let Some(files) = clip.files() {
                    any_ok = true;
                    has_text_or_files = true;
                    let item = clipboard::files_item(&files);
                    if item.checksum != self.last_text {
                        self.last_text = item.checksum.clone();
                        new_item = Some(item);
                    }
                } else {
                    match clip.text() {
                        Read::Value(text) => {
                            any_ok = true;
                            has_text_or_files = true;
                            let normalized = clipboard::normalize_text(&text);
                            let sum = clipboard::checksum(normalized.as_bytes());
                            if !normalized.is_empty() && sum != self.last_text {
                                self.last_text = sum;
                                if normalized.len() as u64 > cfg.storage.max_item_size_bytes {
                                    tracing::warn!(
                                        "Text too large: {} bytes; skipped",
                                        normalized.len()
                                    );
                                } else {
                                    let html = clip.html();
                                    new_item = Some(clipboard::text_item(normalized, html));
                                }
                            }
                        }
                        Read::Empty => any_ok = true,
                        Read::Failed(e) => tracing::debug!("Clipboard text read failed: {}", e),
                    }
                }
            }

            // Images are only taken when the clipboard holds no text:
            // spreadsheet and office apps attach a rendered picture to every
            // text copy, which would otherwise flood the history with
            // screenshots of cells.
            if want_image && !has_text_or_files {
                match clip.image() {
                    Read::Value(image) => {
                        any_ok = true;
                        let sum = clipboard::image_checksum(&image);
                        if sum != self.last_image {
                            self.last_image = sum.clone();
                            new_image = Some((image, sum));
                        }
                    }
                    Read::Empty => any_ok = true,
                    Read::Failed(e) => tracing::debug!("Clipboard image read failed: {}", e),
                }
            }
        }

        if let Some(item) = new_item {
            self.store(item, cfg);
        }
        if let Some((image, sum)) = new_image {
            self.store_image(&image, sum, cfg);
        }

        if any_ok {
            Outcome::Ok
        } else {
            Outcome::Failed
        }
    }

    fn store_image(&mut self, image: &clipboard::RgbaImage, sum: String, cfg: &AppConfig) {
        // A known image is only moved to the top — no second PNG on disk.
        if self.db.has_checksum(&sum).unwrap_or(false) {
            let bump = ClipboardItem::new(
                shared::models::ContentType::Image,
                String::new(),
                String::new(),
                sum,
                0,
            );
            self.store(bump, cfg);
            return;
        }
        match clipboard::store_image(image, sum, cfg.storage.max_item_size_bytes) {
            Ok(Some(item)) => {
                let blob = item.content.clone();
                if !self.store(item, cfg) {
                    let _ = std::fs::remove_file(blob);
                }
            }
            Ok(None) => {}
            Err(e) => tracing::error!("Could not store clipboard image: {}", e),
        }
    }

    /// Insert `item` unless the source app is blacklisted. Returns true when
    /// a new row was created.
    fn store(&mut self, mut item: ClipboardItem, cfg: &AppConfig) -> bool {
        // Looked up only now, for content that is actually new: asking the
        // desktop for the focused window on every poll was the daemon's
        // largest idle cost.
        let app = active_app::name();
        if let Some(app) = &app {
            if active_app::is_blacklisted(app, &cfg.security.blacklisted_apps) {
                tracing::debug!("Skipping capture — app '{}' is blacklisted", app);
                return false;
            }
        }
        item.app_source = app;

        match self.db.insert(&item) {
            Ok(true) => {
                tracing::debug!(
                    "Captured {} ({} bytes, from {:?})",
                    item.content_type.as_str(),
                    item.size_bytes,
                    item.app_source
                );
                true
            }
            Ok(false) => {
                tracing::debug!("Duplicate moved to top");
                false
            }
            Err(e) => {
                tracing::error!("DB insert error: {}", e);
                false
            }
        }
    }
}
