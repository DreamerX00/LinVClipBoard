//! Reading from and writing to the system clipboard, on every platform.
//!
//! `arboard` does the heavy lifting (text, images, HTML and file lists on
//! X11, Wayland data-control and Windows). On Linux `wl-clipboard-rs` is
//! tried first for the formats arboard's X11 path cannot see.

use sha2::{Digest, Sha256};
use shared::config::AppConfig;
use shared::models::{ClipboardItem, ContentType};
use std::path::Path;

pub fn checksum(bytes: &[u8]) -> String {
    let mut hasher = Sha256::new();
    hasher.update(bytes);
    hex::encode(hasher.finalize())
}

/// Result of reading one clipboard format.
#[derive(Debug)]
pub enum Read<T> {
    Value(T),
    /// The clipboard does not hold this format right now — normal.
    Empty,
    /// The clipboard could not be read (locked, backend gone, …).
    Failed(String),
}

fn classify<T>(result: Result<T, arboard::Error>) -> Read<T> {
    match result {
        Ok(v) => Read::Value(v),
        Err(arboard::Error::ContentNotAvailable) => Read::Empty,
        Err(e) => Read::Failed(e.to_string()),
    }
}

/// A lazily (re)connected clipboard handle.
///
/// The connection is not made at construction: at login the daemon can start
/// before the display server is reachable, and failing (or panicking) there
/// used to leave a half-dead daemon behind.
#[derive(Default)]
pub struct Handle {
    inner: Option<arboard::Clipboard>,
}

impl Handle {
    pub fn new() -> Self {
        Self { inner: None }
    }

    /// Drop the connection so the next call reconnects.
    pub fn reset(&mut self) {
        self.inner = None;
    }

    fn clip(&mut self) -> Result<&mut arboard::Clipboard, arboard::Error> {
        if self.inner.is_none() {
            self.inner = Some(arboard::Clipboard::new()?);
        }
        Ok(self.inner.as_mut().expect("just initialised"))
    }

    // ── reading ──────────────────────────────────────────────────────────

    pub fn text(&mut self) -> Read<String> {
        match self.clip() {
            Ok(clip) => match classify(clip.get_text()) {
                Read::Value(t) if t.trim().is_empty() => Read::Empty,
                other => other,
            },
            Err(e) => Read::Failed(e.to_string()),
        }
    }

    pub fn html(&mut self) -> Option<String> {
        #[cfg(unix)]
        if let Some(html) = wayland::read_string("text/html") {
            if !html.trim().is_empty() {
                return Some(html);
            }
        }
        let clip = self.clip().ok()?;
        clip.get().html().ok().filter(|h| !h.trim().is_empty())
    }

    /// Absolute paths of copied files, if the clipboard holds a file list.
    pub fn files(&mut self) -> Option<Vec<String>> {
        #[cfg(unix)]
        if let Some(files) = wayland::read_files() {
            return Some(files);
        }
        let clip = self.clip().ok()?;
        let paths: Vec<String> = clip
            .get()
            .file_list()
            .ok()?
            .into_iter()
            .filter(|p| p.is_absolute())
            .map(|p| p.to_string_lossy().into_owned())
            .collect();
        (!paths.is_empty()).then_some(paths)
    }

    /// The clipboard image as raw RGBA8.
    pub fn image(&mut self) -> Read<RgbaImage> {
        match self.clip() {
            Ok(clip) => match classify(clip.get_image()) {
                Read::Value(img) if img.bytes.is_empty() || img.width == 0 || img.height == 0 => {
                    Read::Empty
                }
                Read::Value(img) => Read::Value(RgbaImage {
                    width: img.width as u32,
                    height: img.height as u32,
                    bytes: img.bytes.into_owned(),
                }),
                Read::Empty => Read::Empty,
                Read::Failed(e) => Read::Failed(e),
            },
            Err(e) => Read::Failed(e.to_string()),
        }
    }

    // ── writing ──────────────────────────────────────────────────────────

    pub fn set_text(&mut self, text: &str) -> Result<(), String> {
        self.clip()
            .and_then(|clip| clip.set_text(text))
            .map_err(|e| e.to_string())
    }

    /// Put HTML on the clipboard together with a plain-text alternative.
    pub fn set_html(&mut self, html: &str, plain: &str) -> Result<(), String> {
        #[cfg(unix)]
        if wayland::write(&[
            ("text/html", html),
            ("text/plain;charset=utf-8", plain),
            ("text/plain", plain),
        ]) {
            return Ok(());
        }
        self.clip()
            .and_then(|clip| clip.set_html(html, Some(plain)))
            .map_err(|e| e.to_string())
    }

    /// Put a file list on the clipboard so a file manager can paste the files.
    pub fn set_files(&mut self, paths: &[String]) -> Result<(), String> {
        #[cfg(unix)]
        {
            let uris = paths
                .iter()
                .map(|p| format!("file://{}", percent_encode_path(p)))
                .collect::<Vec<_>>()
                .join("\n");
            let gnome = format!("copy\n{}", uris);
            if wayland::write(&[
                ("x-special/gnome-copied-files", &gnome),
                ("text/uri-list", &uris),
                ("text/plain", &paths.join("\n")),
            ]) {
                return Ok(());
            }
        }
        self.clip()
            .and_then(|clip| clip.set().file_list(paths))
            .map_err(|e| e.to_string())
    }

    /// Put the PNG at `path` on the clipboard as an image.
    pub fn set_image_file(&mut self, path: &Path) -> Result<(), String> {
        let decoded = image::open(path).map_err(|e| format!("Image read failed: {}", e))?;
        let rgba = decoded.into_rgba8();
        let (width, height) = rgba.dimensions();
        let data = arboard::ImageData {
            width: width as usize,
            height: height as usize,
            bytes: std::borrow::Cow::Owned(rgba.into_raw()),
        };
        self.clip()
            .and_then(|clip| clip.set_image(data))
            .map_err(|e| e.to_string())
    }
}

pub struct RgbaImage {
    pub width: u32,
    pub height: u32,
    pub bytes: Vec<u8>,
}

// ─── Building history items ──────────────────────────────────────────────────

/// Normalise line endings and surrounding whitespace so the same text copied
/// from different apps (CRLF on Windows, LF elsewhere) deduplicates.
pub fn normalize_text(text: &str) -> String {
    text.replace("\r\n", "\n").trim().to_string()
}

fn preview_of(text: &str) -> String {
    text.chars().take(200).collect()
}

/// Build the history item for copied text. `html` is the HTML flavour of the
/// same copy, when the source app provided one.
pub fn text_item(normalized: String, html: Option<String>) -> ClipboardItem {
    let sum = checksum(normalized.as_bytes());

    if let Some(html) = html {
        let preview = html2text::from_read(html.as_bytes(), 200)
            .unwrap_or_default()
            .trim()
            .chars()
            .take(200)
            .collect::<String>();
        let preview = if preview.is_empty() {
            preview_of(&normalized)
        } else {
            preview
        };
        let size = html.len() as u64;
        return ClipboardItem::new(ContentType::Html, html, preview, sum, size);
    }

    let is_single_url = (normalized.starts_with("http://") || normalized.starts_with("https://"))
        && !normalized.contains(char::is_whitespace)
        && normalized.len() < 2048;
    if is_single_url {
        let preview = normalized
            .split_once("://")
            .map(|(_, rest)| rest.split('/').next().unwrap_or(rest))
            .unwrap_or(&normalized)
            .to_string();
        let size = normalized.len() as u64;
        return ClipboardItem::new(ContentType::Uri, normalized, preview, sum, size);
    }

    let preview = preview_of(&normalized);
    let size = normalized.len() as u64;
    ClipboardItem::new(ContentType::PlainText, normalized, preview, sum, size)
}

/// Build the history item for a copied file list.
pub fn files_item(files: &[String]) -> ClipboardItem {
    let content = serde_json::to_string(files).unwrap_or_else(|_| "[]".to_string());
    let name = |f: &String| {
        // Split on both separators so Windows paths get a file name on any OS.
        f.rsplit(['/', '\\'])
            .find(|part| !part.is_empty())
            .unwrap_or(f)
            .to_string()
    };
    let shown: Vec<String> = files.iter().take(3).map(name).collect();
    let preview = if files.len() > 3 {
        format!("{} +{} more", shown.join(", "), files.len() - 3)
    } else {
        shown.join(", ")
    };
    // Prefixed so a file list never collides with text listing the same paths.
    let sum = checksum(format!("files:{}", content).as_bytes());
    let size = content.len() as u64;
    ClipboardItem::new(ContentType::Files, content, preview, sum, size)
}

/// Checksum identifying an image: dimensions plus pixel data.
pub fn image_checksum(image: &RgbaImage) -> String {
    let mut hasher = Sha256::new();
    hasher.update(image.width.to_le_bytes());
    hasher.update(image.height.to_le_bytes());
    hasher.update(&image.bytes);
    hex::encode(hasher.finalize())
}

/// Encode `image` as PNG into the blob directory and build its history item.
/// Returns `Ok(None)` when the encoded file exceeds `max_bytes`.
pub fn store_image(
    image: &RgbaImage,
    sum: String,
    max_bytes: u64,
) -> Result<Option<ClipboardItem>, String> {
    let blob_dir = AppConfig::blob_dir();
    std::fs::create_dir_all(&blob_dir).map_err(|e| e.to_string())?;
    let blob_path = blob_dir.join(format!("{}.png", uuid::Uuid::new_v4()));

    image::save_buffer(
        &blob_path,
        &image.bytes,
        image.width,
        image.height,
        image::ExtendedColorType::Rgba8,
    )
    .map_err(|e| format!("PNG encode failed: {}", e))?;

    let size = std::fs::metadata(&blob_path).map(|m| m.len()).unwrap_or(0);
    if size > max_bytes {
        let _ = std::fs::remove_file(&blob_path);
        tracing::warn!("Image too large: {} bytes (limit {})", size, max_bytes);
        return Ok(None);
    }

    Ok(Some(ClipboardItem::new(
        ContentType::Image,
        blob_path.to_string_lossy().into_owned(),
        format!("Image {}x{}", image.width, image.height),
        sum,
        size,
    )))
}

/// Percent-encode a path for a `file://` URI (everything except the
/// unreserved characters and `/`).
#[cfg(unix)]
pub fn percent_encode_path(path: &str) -> String {
    let mut out = String::with_capacity(path.len());
    for b in path.bytes() {
        match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'.' | b'_' | b'~' | b'/' => {
                out.push(b as char)
            }
            _ => out.push_str(&format!("%{:02X}", b)),
        }
    }
    out
}

/// Decode `%XX` sequences in a `file://` URI path.
#[cfg(unix)]
pub fn percent_decode(s: &str) -> String {
    let bytes = s.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%' && i + 2 < bytes.len() {
            if let Some(byte) = std::str::from_utf8(&bytes[i + 1..i + 3])
                .ok()
                .and_then(|hex| u8::from_str_radix(hex, 16).ok())
            {
                out.push(byte);
                i += 3;
                continue;
            }
        }
        out.push(bytes[i]);
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

/// Wayland-native access for formats arboard cannot reach. Every function
/// fails fast (returns `None`/`false`) off Wayland or without data-control.
#[cfg(unix)]
mod wayland {
    use wl_clipboard_rs::copy::{self, MimeType as CopyMime, Options};
    use wl_clipboard_rs::paste::{get_contents, ClipboardType, MimeType, Seat};

    fn on_wayland() -> bool {
        std::env::var_os("WAYLAND_DISPLAY").is_some()
    }

    pub fn read_string(mime: &str) -> Option<String> {
        if !on_wayland() {
            return None;
        }
        let (mut reader, _) = get_contents(
            ClipboardType::Regular,
            Seat::Unspecified,
            MimeType::Specific(mime),
        )
        .ok()?;
        let mut buf = String::new();
        std::io::Read::read_to_string(&mut reader, &mut buf).ok()?;
        Some(buf)
    }

    pub fn read_files() -> Option<Vec<String>> {
        let raw =
            read_string("x-special/gnome-copied-files").or_else(|| read_string("text/uri-list"))?;
        let paths: Vec<String> = raw
            .lines()
            .map(str::trim)
            .filter(|l| !l.is_empty() && !l.starts_with('#') && *l != "copy" && *l != "cut")
            .filter_map(|l| l.strip_prefix("file://"))
            .map(super::percent_decode)
            .collect();
        (!paths.is_empty()).then_some(paths)
    }

    /// Offer several MIME types at once. Returns false when not possible.
    pub fn write(flavours: &[(&str, &str)]) -> bool {
        if !on_wayland() {
            return false;
        }
        let sources = flavours
            .iter()
            .map(|(mime, data)| copy::MimeSource {
                source: copy::Source::Bytes(data.as_bytes().to_vec().into()),
                mime_type: CopyMime::Specific((*mime).to_string()),
            })
            .collect();
        Options::new().copy_multi(sources).is_ok()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn text_is_classified_by_content() {
        let plain = text_item(normalize_text("  hello\r\nworld  "), None);
        assert_eq!(plain.content_type, ContentType::PlainText);
        assert_eq!(plain.content, "hello\nworld");

        let url = text_item(normalize_text("https://example.com/a/b?c=1"), None);
        assert_eq!(url.content_type, ContentType::Uri);
        assert_eq!(url.preview_text, "example.com");

        // A URL followed by other words is ordinary text.
        let sentence = text_item(normalize_text("https://example.com is down"), None);
        assert_eq!(sentence.content_type, ContentType::PlainText);

        let html = text_item("Bold".to_string(), Some("<b>Bold</b>".to_string()));
        assert_eq!(html.content_type, ContentType::Html);
        assert_eq!(html.content, "<b>Bold</b>");
        assert!(html.preview_text.contains("Bold"));
    }

    #[test]
    fn same_text_with_different_line_endings_deduplicates() {
        let unix = text_item(normalize_text("a\nb"), None);
        let windows = text_item(normalize_text("a\r\nb\r\n"), None);
        assert_eq!(unix.checksum, windows.checksum);
    }

    #[test]
    fn file_previews_use_file_names_on_both_path_styles() {
        let item = files_item(&[
            "/home/u/a.txt".to_string(),
            r"C:\Users\u\b.png".to_string(),
            "/x/c".to_string(),
            "/x/d".to_string(),
        ]);
        assert_eq!(item.content_type, ContentType::Files);
        assert_eq!(item.preview_text, "a.txt, b.png, c +1 more");
        let text = text_item("/home/u/a.txt".to_string(), None);
        assert_ne!(item.checksum, text.checksum);
    }

    #[test]
    fn image_checksum_depends_on_shape_and_pixels() {
        let a = RgbaImage {
            width: 2,
            height: 1,
            bytes: vec![0; 8],
        };
        let b = RgbaImage {
            width: 1,
            height: 2,
            bytes: vec![0; 8],
        };
        let c = RgbaImage {
            width: 2,
            height: 1,
            bytes: vec![1; 8],
        };
        assert_ne!(image_checksum(&a), image_checksum(&b));
        assert_ne!(image_checksum(&a), image_checksum(&c));
        assert_eq!(
            image_checksum(&a),
            image_checksum(&RgbaImage {
                width: 2,
                height: 1,
                bytes: vec![0; 8]
            })
        );
    }

    #[cfg(unix)]
    #[test]
    fn file_uri_paths_round_trip() {
        let path = "/home/u/My Files/naïve #1.txt";
        let encoded = percent_encode_path(path);
        assert_eq!(encoded, "/home/u/My%20Files/na%C3%AFve%20%231.txt");
        assert_eq!(percent_decode(&encoded), path);
        // Malformed or trailing escapes are kept verbatim rather than panicking.
        assert_eq!(percent_decode("100%"), "100%");
        assert_eq!(percent_decode("a%2"), "a%2");
        assert_eq!(percent_decode("a%zzb"), "a%zzb");
        assert_eq!(percent_decode("a%41"), "aA");
    }
}
