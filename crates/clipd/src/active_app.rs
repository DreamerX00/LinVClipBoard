//! Which application is in the foreground — recorded as the source of a copy
//! and matched against the capture blacklist.

/// Name of the focused application, lower-cased, if it can be determined.
#[cfg(windows)]
pub fn name() -> Option<String> {
    platform::windows::focus::foreground_app_name()
}

/// Name of the focused application, lower-cased, if it can be determined.
///
/// Tries X11 (`xdotool`), then Sway (`swaymsg`) and Hyprland (`hyprctl`).
/// GNOME and KDE Wayland do not expose the focused window to other
/// processes, so there the result is `None`.
#[cfg(unix)]
pub fn name() -> Option<String> {
    use std::process::{Command, Stdio};

    let run = |program: &str, args: &[&str]| -> Option<Vec<u8>> {
        let out = Command::new(program)
            .args(args)
            .stdin(Stdio::null())
            .stderr(Stdio::null())
            .output()
            .ok()?;
        out.status.success().then_some(out.stdout)
    };

    if let Some(out) = run("xdotool", &["getactivewindow", "getwindowclassname"]) {
        let name = String::from_utf8_lossy(&out).trim().to_lowercase();
        if !name.is_empty() {
            return Some(name);
        }
    }

    if std::env::var_os("SWAYSOCK").is_some() {
        if let Some(out) = run("swaymsg", &["-t", "get_tree"]) {
            if let Ok(tree) = serde_json::from_slice::<serde_json::Value>(&out) {
                if let Some(name) = find_focused_app(&tree) {
                    return Some(name.to_lowercase());
                }
            }
        }
    }

    if std::env::var_os("HYPRLAND_INSTANCE_SIGNATURE").is_some() {
        if let Some(out) = run("hyprctl", &["activewindow"]) {
            let text = String::from_utf8_lossy(&out);
            for line in text.lines() {
                if let Some(class) = line.trim().strip_prefix("class:") {
                    let name = class.trim().to_lowercase();
                    if !name.is_empty() {
                        return Some(name);
                    }
                }
            }
        }
    }

    None
}

/// Recursively find the `app_id` (Wayland) or `window_properties.class`
/// (XWayland) of the focused node in a Sway tree.
#[cfg(unix)]
fn find_focused_app(node: &serde_json::Value) -> Option<String> {
    if node.get("focused").and_then(|v| v.as_bool()) == Some(true) {
        if let Some(app_id) = node.get("app_id").and_then(|v| v.as_str()) {
            if !app_id.is_empty() {
                return Some(app_id.to_string());
            }
        }
        if let Some(class) = node
            .get("window_properties")
            .and_then(|wp| wp.get("class"))
            .and_then(|v| v.as_str())
        {
            if !class.is_empty() {
                return Some(class.to_string());
            }
        }
    }

    ["nodes", "floating_nodes"]
        .iter()
        .filter_map(|key| node.get(*key).and_then(|v| v.as_array()))
        .flatten()
        .find_map(find_focused_app)
}

/// Case-insensitive substring match of `app_name` against the blacklist.
pub fn is_blacklisted(app_name: &str, blacklist: &[String]) -> bool {
    let lower = app_name.to_lowercase();
    blacklist
        .iter()
        .filter(|b| !b.trim().is_empty())
        .any(|b| lower.contains(&b.trim().to_lowercase()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn blacklist_matches_substrings_case_insensitively() {
        let list = vec!["KeePassXC".to_string(), "  ".to_string()];
        assert!(is_blacklisted("org.keepassxc.KeePassXC", &list));
        assert!(is_blacklisted("keepassxc.exe", &list));
        assert!(!is_blacklisted("firefox", &list));
        // A blank entry must not match everything.
        assert!(!is_blacklisted("anything", &["".to_string()]));
    }

    #[cfg(unix)]
    #[test]
    fn finds_focused_app_in_sway_tree() {
        let tree = serde_json::json!({
            "nodes": [
                { "focused": false, "app_id": "foot" },
                { "nodes": [], "floating_nodes": [
                    { "focused": true, "app_id": null,
                      "window_properties": { "class": "Firefox" } }
                ]}
            ]
        });
        assert_eq!(find_focused_app(&tree).as_deref(), Some("Firefox"));
    }
}
