//! Parsing of the global-shortcut strings stored in the config
//! (`Ctrl+/`, `Super+V`, `Ctrl+Shift+V`, `Alt+Space`, …).
//!
//! Kept platform-neutral so the same parser feeds the Windows keyboard hook,
//! the Tauri global-shortcut plugin and the GNOME keybinding writer.

use crate::error::PlatformError;

/// A parsed shortcut: a set of modifiers plus exactly one key.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Shortcut {
    pub ctrl: bool,
    pub alt: bool,
    pub shift: bool,
    pub superkey: bool,
    pub key: Key,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Key {
    /// `A`..`Z` (stored uppercase).
    Letter(char),
    /// `0`..`9`.
    Digit(char),
    /// `F1`..`F24`.
    Function(u8),
    Space,
    /// One of ``/ ; = , - . ` [ \ ] '``.
    Punct(char),
}

const PUNCT: &[(char, &str)] = &[
    ('/', "Slash"),
    (';', "Semicolon"),
    ('=', "Equal"),
    (',', "Comma"),
    ('-', "Minus"),
    ('.', "Period"),
    ('`', "Backquote"),
    ('[', "BracketLeft"),
    ('\\', "Backslash"),
    (']', "BracketRight"),
    ('\'', "Quote"),
];

impl Shortcut {
    /// Parse a shortcut string. Modifier names are case-insensitive and
    /// accept the usual aliases; at least one modifier is required, because a
    /// bare key as a system-wide shortcut would swallow ordinary typing.
    pub fn parse(text: &str) -> Result<Self, PlatformError> {
        let err = |why: &str| PlatformError::Shortcut(format!("'{}': {}", text, why));
        let trimmed = text.trim();
        if trimmed.is_empty() {
            return Err(err("empty shortcut"));
        }

        // A trailing "+" means the key itself is "+", which nothing here binds.
        let parts: Vec<&str> = trimmed.split('+').map(str::trim).collect();
        if parts.iter().any(|p| p.is_empty()) {
            return Err(err("malformed shortcut"));
        }

        let (key_part, mod_parts) = parts.split_last().expect("non-empty");
        let mut sc = Shortcut {
            ctrl: false,
            alt: false,
            shift: false,
            superkey: false,
            key: Key::Space,
        };
        for m in mod_parts {
            match m.to_ascii_lowercase().as_str() {
                "ctrl" | "control" => sc.ctrl = true,
                "alt" | "option" => sc.alt = true,
                "shift" => sc.shift = true,
                "super" | "win" | "windows" | "meta" | "cmd" | "command" => sc.superkey = true,
                other => return Err(err(&format!("unknown modifier '{}'", other))),
            }
        }
        if !(sc.ctrl || sc.alt || sc.shift || sc.superkey) {
            return Err(err(
                "at least one modifier (Ctrl, Alt, Shift, Super) is required",
            ));
        }

        sc.key = parse_key(key_part).ok_or_else(|| err(&format!("unknown key '{}'", key_part)))?;
        Ok(sc)
    }

    /// Canonical spelling: `Ctrl+Alt+Shift+Super+Key`.
    pub fn canonical(&self) -> String {
        let mut out = String::new();
        for (on, name) in [
            (self.ctrl, "Ctrl"),
            (self.alt, "Alt"),
            (self.shift, "Shift"),
            (self.superkey, "Super"),
        ] {
            if on {
                out.push_str(name);
                out.push('+');
            }
        }
        match &self.key {
            Key::Letter(c) | Key::Digit(c) | Key::Punct(c) => out.push(*c),
            Key::Function(n) => out.push_str(&format!("F{}", n)),
            Key::Space => out.push_str("Space"),
        }
        out
    }

    /// Spelling understood by the Tauri global-shortcut plugin, which wants
    /// key *codes* (`Slash`, `KeyV`, `Digit1`) rather than characters.
    pub fn accelerator(&self) -> String {
        let mut out = String::new();
        for (on, name) in [
            (self.ctrl, "Control"),
            (self.alt, "Alt"),
            (self.shift, "Shift"),
            (self.superkey, "Super"),
        ] {
            if on {
                out.push_str(name);
                out.push('+');
            }
        }
        match &self.key {
            Key::Letter(c) => out.push_str(&format!("Key{}", c)),
            Key::Digit(c) => out.push_str(&format!("Digit{}", c)),
            Key::Function(n) => out.push_str(&format!("F{}", n)),
            Key::Space => out.push_str("Space"),
            Key::Punct(c) => out.push_str(
                PUNCT
                    .iter()
                    .find(|(p, _)| p == c)
                    .map(|(_, name)| *name)
                    .unwrap_or("Slash"),
            ),
        }
        out
    }

    /// GNOME / GTK accelerator spelling, e.g. `<Control><Shift>v`, `<Super>v`,
    /// `<Control>slash`.
    /// The shortcut as a `preferred_trigger` for the XDG desktop portal's
    /// GlobalShortcuts interface (the freedesktop "shortcuts" format):
    /// `LOGO+v`, `CTRL+SHIFT+v`, `ALT+space`.
    pub fn portal_trigger(&self) -> String {
        let mut parts: Vec<String> = [
            (self.ctrl, "CTRL"),
            (self.alt, "ALT"),
            (self.shift, "SHIFT"),
            (self.superkey, "LOGO"),
        ]
        .iter()
        .filter(|(on, _)| *on)
        .map(|(_, name)| name.to_string())
        .collect();
        // The key part is an XKB keysym name, the same as in a GTK accelerator.
        let accelerator = self.gtk_accelerator();
        let key = accelerator.rsplit('>').next().unwrap_or_default();
        parts.push(key.to_string());
        parts.join("+")
    }

    pub fn gtk_accelerator(&self) -> String {
        let mut out = String::new();
        for (on, name) in [
            (self.ctrl, "<Control>"),
            (self.alt, "<Alt>"),
            (self.shift, "<Shift>"),
            (self.superkey, "<Super>"),
        ] {
            if on {
                out.push_str(name);
            }
        }
        match &self.key {
            Key::Letter(c) => out.push(c.to_ascii_lowercase()),
            Key::Digit(c) => out.push(*c),
            Key::Function(n) => out.push_str(&format!("F{}", n)),
            Key::Space => out.push_str("space"),
            Key::Punct(c) => out.push_str(match c {
                '/' => "slash",
                ';' => "semicolon",
                '=' => "equal",
                ',' => "comma",
                '-' => "minus",
                '.' => "period",
                '`' => "grave",
                '[' => "bracketleft",
                '\\' => "backslash",
                ']' => "bracketright",
                _ => "apostrophe",
            }),
        }
        out
    }

    /// Windows virtual-key code of the non-modifier key.
    pub fn virtual_key(&self) -> u32 {
        match &self.key {
            Key::Letter(c) | Key::Digit(c) => *c as u32,
            Key::Function(n) => 0x70 + (*n as u32 - 1),
            Key::Space => 0x20,
            Key::Punct(c) => match c {
                ';' => 0xBA,
                '=' => 0xBB,
                ',' => 0xBC,
                '-' => 0xBD,
                '.' => 0xBE,
                '/' => 0xBF,
                '`' => 0xC0,
                '[' => 0xDB,
                '\\' => 0xDC,
                ']' => 0xDD,
                _ => 0xDE,
            },
        }
    }
}

fn parse_key(part: &str) -> Option<Key> {
    let mut chars = part.chars();
    if let (Some(c), None) = (chars.next(), chars.clone().next()) {
        if c.is_ascii_alphabetic() {
            return Some(Key::Letter(c.to_ascii_uppercase()));
        }
        if c.is_ascii_digit() {
            return Some(Key::Digit(c));
        }
        if PUNCT.iter().any(|(p, _)| *p == c) {
            return Some(Key::Punct(c));
        }
        return None;
    }

    let lower = part.to_ascii_lowercase();
    if lower == "space" {
        return Some(Key::Space);
    }
    if let Some(n) = lower.strip_prefix('f').and_then(|n| n.parse::<u8>().ok()) {
        return (1..=24).contains(&n).then_some(Key::Function(n));
    }
    // Code-style names: KeyV, Digit1, Slash, …
    if let Some(rest) = lower.strip_prefix("key") {
        let mut it = rest.chars();
        if let (Some(c), None) = (it.next(), it.next()) {
            if c.is_ascii_alphabetic() {
                return Some(Key::Letter(c.to_ascii_uppercase()));
            }
        }
    }
    if let Some(rest) = lower.strip_prefix("digit") {
        let mut it = rest.chars();
        if let (Some(c), None) = (it.next(), it.next()) {
            if c.is_ascii_digit() {
                return Some(Key::Digit(c));
            }
        }
    }
    PUNCT
        .iter()
        .find(|(_, name)| name.eq_ignore_ascii_case(part))
        .map(|(c, _)| Key::Punct(*c))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn portal_triggers_use_the_freedesktop_format() {
        let trigger = |s: &str| Shortcut::parse(s).unwrap().portal_trigger();
        assert_eq!(trigger("Super+V"), "LOGO+v");
        assert_eq!(trigger("Ctrl+Shift+V"), "CTRL+SHIFT+v");
        assert_eq!(trigger("Alt+Space"), "ALT+space");
        assert_eq!(trigger("Ctrl+/"), "CTRL+slash");
        assert_eq!(trigger("Ctrl+Alt+F10"), "CTRL+ALT+F10");
    }

    #[test]
    fn parses_the_two_defaults() {
        let linux = Shortcut::parse("Ctrl+/").unwrap();
        assert!(linux.ctrl && !linux.superkey);
        assert_eq!(linux.key, Key::Punct('/'));
        assert_eq!(linux.accelerator(), "Control+Slash");
        assert_eq!(linux.gtk_accelerator(), "<Control>slash");
        assert_eq!(linux.virtual_key(), 0xBF);

        let win = Shortcut::parse("Super+V").unwrap();
        assert!(win.superkey && !win.ctrl);
        assert_eq!(win.key, Key::Letter('V'));
        assert_eq!(win.accelerator(), "Super+KeyV");
        assert_eq!(win.gtk_accelerator(), "<Super>v");
        assert_eq!(win.virtual_key(), 0x56);
    }

    #[test]
    fn aliases_and_case_are_normalised() {
        let sc = Shortcut::parse(" win + shift + v ").unwrap();
        assert_eq!(sc.canonical(), "Shift+Super+V");
        assert_eq!(
            Shortcut::parse("control+alt+f5").unwrap().canonical(),
            "Ctrl+Alt+F5"
        );
        assert_eq!(Shortcut::parse("Alt+Space").unwrap().virtual_key(), 0x20);
        assert_eq!(Shortcut::parse("Ctrl+KeyV").unwrap().canonical(), "Ctrl+V");
        assert_eq!(Shortcut::parse("Ctrl+Slash").unwrap().canonical(), "Ctrl+/");
    }

    #[test]
    fn rejects_bad_input() {
        for bad in [
            "",
            "V",
            "Ctrl+",
            "Ctrl++",
            "Hyper+V",
            "Ctrl+Enter",
            "Ctrl+VV",
            "Ctrl+F99",
        ] {
            assert!(
                Shortcut::parse(bad).is_err(),
                "{:?} should be rejected",
                bad
            );
        }
    }

    #[test]
    fn canonical_form_round_trips() {
        for s in [
            "Ctrl+/",
            "Super+V",
            "Ctrl+Shift+V",
            "Alt+Space",
            "Ctrl+Alt+F12",
            "Super+;",
        ] {
            let sc = Shortcut::parse(s).unwrap();
            assert_eq!(Shortcut::parse(&sc.canonical()).unwrap(), sc);
            assert_eq!(Shortcut::parse(&sc.accelerator()).unwrap(), sc);
        }
    }
}
