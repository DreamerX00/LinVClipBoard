# Changelog

All notable changes to this project are documented here. Versions follow
[SemVer](https://semver.org/); release artifacts are published on the
[Releases](https://github.com/DreamerX00/LinVClipBoard/releases) page.

## [3.5.0] - 2026-12-31

### 🎨 Surface styles

- **24 "morphism" surface styles, separate from the colour theme.** Settings → Appearance → Style: Glass, Frosted, Liquid Glass, Lens, Acrylic, Mica, Aurora, Clay, Neumorphism, Neumorphism Inset, Skeuomorphism, Metallic, Paper, Flat, Wireframe, Bento, Minimal Mono, Neubrutalism, Skew, Gradient Mesh, Holographic, Retro Pixel, Cyber and Y2K Aqua. Every style works with every colour theme, light or dark. Each card in the picker is a live preview. `ui.morphism = "none"` keeps the classic look.

### 🪟 Windows

- **Win+V over the taskbar Search no longer closes Search.** Over Search or Start, the overlay now opens beside the flyout without taking the focus (`WS_EX_NOACTIVATE`, `SW_SHOWNOACTIVATE`). Clicks on it, and ↑ ↓ PgUp PgDn Enter Esc, are taken by low-level hooks and replayed in the UI, so the search box keeps focus and a pick is pasted straight into it. A click elsewhere, or Search closing, closes the overlay. If the flyout would hide more than a quarter of the overlay, it falls back to the previous behaviour.

### 🐧 Linux

- **Super+V opens the clipboard on every workspace (GNOME Wayland).** An overlay left mapped on another workspace was re-presented without an activation token, so GNOME showed "LinVClipBoard is ready" instead. It is now re-mapped, which puts it on the current workspace with focus.
- **Super+V no longer drifts back to GNOME's notification list.** Any LinVClipBoard process bound to a different shortcut (a second instance, an old build) reset `toggle-message-tray`. Super+V then opened the notification list while the clipboard was still bound to it. Only the instance that took the key gives it back now.
- **Global shortcut through the desktop portal.** New setting: Settings → Keyboard → Registration method (`ui.shortcut_backend`). It uses the XDG GlobalShortcuts portal (GNOME 48+, KDE, Hyprland…) and is the default on non-GNOME Wayland. GNOME keeps its custom keybinding unless you choose the portal.

## [3.4.1] - 2026-12-30

### ✨ UI Sharpness & Polish

- **Sharper text on Windows and Linux.** Windows now uses an opaque WebView2 window (`transparent: false`, native DWM shadow and rounded corners) so ClearType subpixel rendering works instead of soft greyscale text. Removed `-webkit-font-smoothing: antialiased` on Linux so WebKitGTK honours the desktop's subpixel font setting.
- **Whole-pixel zoom and crisp HiDPI thumbnails.** Root `font-size` snaps to whole pixels at every zoom level (`Math.round`), image thumbnails request `devicePixelRatio`-scaled dimensions, and downscaling now uses a Catmull-Rom filter instead of a box filter.

### 🪟 Windows

- **Overlay always opens in front — including over the taskbar Search bar.** Re-asserts `HWND_TOPMOST` and takes the foreground via `AttachThreadInput` on every show, detects Windows shell surfaces (`SearchHost.exe`, `StartMenuExperienceHost.exe`, etc.), waits for the Windows key to be released, dismisses stubborn shell pop-ups that remain above `HWND_TOPMOST`, and copies safely instead of sending a stray `Ctrl+V` when opened over a shell pop-up.

### 🐧 Linux

- **Works across workspaces and GNOME Activities overview.** Enabled `visibleOnAllWorkspaces`, re-asserted `alwaysOnTop` on show, and automatically exits GNOME's Activities overview (`OverviewActive` via `gdbus`) when the overlay is summoned from the workspace/window canvas.

### 🐛 Fixed

- **Draggable window while Settings and dialogs are open.** Dialog headers (Settings, Cheat Sheet, QR Code, Snippet Variables, Update Modal) now carry `data-tauri-drag-region` and notify the backend (`overlay_drag_started`) so the window can be moved without closing the dialog first.

## [3.4.0] - 2026-12-29

### 🪟 Windows

- **The history shows up.** The named-pipe reader took whatever a single `read` returned as the whole message, so every reply larger than one pipe buffer was truncated and failed to parse — the window opened and stayed empty. Messages are now read to their declared length on every platform.
- **`Win+V` opens LinVClipBoard.** Windows reserves that combination and refuses a normal hotkey registration for it, so the app installs a low-level keyboard hook that swallows the `V` before the shell sees it (and keeps the Start menu from opening when Win is released). It is the default shortcut on Windows; existing installs still on the old default `Ctrl+/` are migrated once. Limitation: while a window running as administrator has focus, Windows hides key presses from normal programs and the built-in panel opens.
- **Screenshots and images are captured and can be pasted back.** Image capture and image paste were stubs ("not yet implemented"). The Windows daemon now runs the same capture and paste code as Linux: text, HTML (with a plain-text alternative), copied files and images.
- **Picking an item pastes it.** The overlay remembers which window had focus, gives it focus back and sends `Ctrl+V` (virtual-key based, so it works on non-Latin keyboard layouts).
- **No console window.** `clipd.exe` is a GUI-subsystem program in release builds and is started without a console; it logs to `%LOCALAPPDATA%\LinVClipBoard\logs\clipd.log`.
- **Event-driven capture.** The monitor reads the clipboard only when the clipboard sequence number changes instead of polling the text every 300 ms, records the source application, honours the app blacklist, and skips content that password managers mark as private (`ExcludeClipboardContentFromMonitorProcessing`, `CanIncludeInClipboardHistory`).
- **Autostart starts the app, not just the daemon.** The Run entry now launches `linvclip-ui.exe --hidden`, so `Win+V` works after a reboot; old `clipd.exe` entries are rewritten by the installer. Quitting from the tray also stops the daemon.
- The app starts the daemon itself, waits for it, shows a "daemon not running" state with a Start button instead of an empty list, and restarts it if it disappears.

### 🐧 Linux

- **The shortcut works on GNOME Wayland.** Wayland does not let applications grab keys, so on GNOME the app now creates (and keeps up to date) a custom keybinding that runs `linvclip-ui --toggle`. `Super+V` is supported: GNOME's own binding for the notification list keeps `Super+M`. On other Wayland compositors Settings shows the command to bind.
- `linvclip-ui` is single-instance: a second launch toggles the running overlay instead of starting another window and tray icon. New flags: `--toggle`, `--show`, `--hide`, `--hidden`, `--quit`.
- **The daemon no longer re-reads the clipboard four times a second.** With an image on the clipboard that meant transferring, decoding and hashing it every 250 ms — roughly 0.1 s of CPU per read for a 4K image, against a 5% CPU quota. Changes are now signalled by XFixes (X11, and GNOME where clipboard access runs through XWayland) with a slow safety poll; elsewhere polling backs off while the same image sits on the clipboard. The focused-window lookup (up to three subprocesses per poll) only runs when something new was actually copied. Measured with a release build: 0% CPU and 9 MB idle, ~1% CPU while a 4K image sits on the clipboard.
- The systemd unit's limits were raised from `MemoryMax=50M` / `CPUQuota=5%` to `512M` / `50%`: capturing one 4K screenshot peaks at ~42 MB, larger captures need more.
- The IPC server no longer panics at login when it starts before the display server; the clipboard connection is made lazily and re-made after failures. If the display server itself restarts, the daemon exits with a failure status so systemd starts a fresh one (the X11 clipboard backend cannot reconnect inside a running process) — capture resumes within about ten seconds instead of never.
- Emoji, symbols, GIF links and merged items are put on the clipboard by the daemon. Set from the short-lived UI handle they could vanish as soon as the handle was dropped.
- Login autostart starts the tray app hidden (`--hidden`) instead of popping the overlay open.

### ✨ Both platforms

- Settings apply immediately: the daemon keeps the live configuration instead of answering `GetConfig` from the copy it read at startup (changes looked reverted until the daemon restarted). Incognito, the blacklist and storage limits take effect without a restart.
- New settings `ui.hide_on_blur` (close the overlay when it loses focus) and `ui.auto_paste`.
- Tags are returned with items (they were stored but never sent to the UI).
- The history refreshes when a duplicate is moved to the top, not only when the item count changes; the tray menu is rebuilt only then, instead of every 5 seconds.
- A tray left-click toggles the overlay once (it used to fire on press and on release).
- `clipctl paste|pin|delete|tag <id>` accept the short IDs that `clipctl list` prints; `clipctl list` no longer panics on previews with multi-byte characters at the cut-off. New: `clipctl stop`.
- `LINVCLIP_DEBUG=1 linvclip-ui` prints why the overlay showed, hid or ignored a focus change.
- Regex search reports the real number of matches, so further pages load.
- Images are deduplicated before a second PNG is written; list thumbnails are scaled down instead of sending every full-size image to the webview; the webview can only read image files from the daemon's blob directory.
- `LINVCLIP_INSTANCE=<name>` runs a fully separate instance (own config, data, socket/pipe and GNOME keybinding) next to an installed copy.

### 🎨 Interface

- **Keyboard navigation works from the moment the overlay opens.** With the search box focused (it always is on open) only Escape and Ctrl-combinations were handled, so the arrow keys and Enter did nothing. Arrows, Page keys and Enter now drive the list from the search box, typing anywhere searches, and single-letter bindings never fire while typing.
- Keyboard actions act on the row you see: with a filter active they used to index into the unfiltered list and paste, pin or delete a different item. Enter and Delete no longer act on the hidden clipboard list while another tab is open; the emoji, symbol and GIF grids and the snippet list are arrow-key navigable, and `Ctrl+Tab` / `Ctrl+1…6` switch tabs.
- Every time the overlay opens it starts on the Clipboard tab with the newest item selected, the search cleared and focused, and fresh data.
- A visible "clipboard daemon is not running" state with Start and Retry replaces the empty window; "history is empty", "no results" and "nothing matches this filter" are separate states.
- Layout is flex/grid throughout and fills whatever size the window has: nothing overflows at the 320 px minimum or at 150% zoom, tab labels no longer run off the edge, long strings wrap or ellipsize, and the list is the only scrolling area. Hover actions overlay the row instead of shifting it.
- Rows show a relative time under Pinned / Today / Yesterday / date headings instead of a bare `HH:MM:SS`. The 5-second refresh no longer rebuilds every row (scroll position, selection and thumbnails survive it).
- Toolbar and row icons are inline SVG, so they are the same size on every platform instead of depending on the system emoji font. `backdrop-filter` is gone (a frequent source of flicker in WebKitGTK); surfaces are opaque with a rounded border.
- Theme, accent colour, zoom and window size have one source of truth (the config) and apply live; settings save automatically. One code path resizes the window.
- **Settings → Keyboard** shows the global shortcut, whether it is active and how it is registered, with a recorder, a `Win+V` / `Super+V` preset and reset — instead of instructions for creating an OS shortcut by hand. **Settings → General** gains *Paste automatically*, *Hide when focus is lost* and *Launch at startup* (Windows: Run key, Linux: XDG autostart entry).
- The window can be dragged by its title bar without closing: on Wayland the compositor takes keyboard focus for the duration of the move, which must not count as the user clicking elsewhere.
- The cheat sheet opens with `F1` (was `Ctrl+/`, which is the default global shortcut on Linux, so the desktop closed the overlay instead). Customised keybindings are kept; only the stored copy of the old default is migrated.
- Dialogs use the in-app confirm dialog instead of `window.confirm`; external links open through the system browser.
- Also fixed: a search typed while a request was in flight was dropped; items beyond the first page could not be reached through a filter; "Save as snippet" updated a snippet that did not exist; colour history showed blank swatches; the keybinding editor could bind a bare modifier; vim mode lost Enter-to-paste.
- `styles.css` (4,500 lines) is split into five files under `src/styles/` with the dead rules removed. A browser preview harness with a mocked backend lives in `crates/linvclip-ui/dev/`.

### 🔧 Build

- `openssl-sys` 0.9.111 → 0.9.119 (and `openssl` 0.10.83): the old version refuses to build against OpenSSL 4, which current distributions ship.
- The `platform` crate lost its unused IPC and clipboard abstractions (and the `enigo` and `notify` dependencies); it now holds the OS-specific code that is actually used.

## [3.3.2] - 2026-09-23

Fixed Final Bugs of This Version Now Use It Howerver You Like

## [Unreleased]

### 🐛 Fixed

- **GIF tab works again, and stays working when the KLIPY key is rotated.** The key used to be compiled into every build, so a rotated or revoked key broke GIF search in every released version at once (the error users saw was "Couldn't load GIF categories … error sending request"). The app now downloads the key and API endpoint from [`gif-provider.json`](gif-provider.json) on the `main` branch at runtime, caches it for 6 hours, and re-downloads it immediately when KLIPY rejects the current key. Rotating the key is a one-line commit; no rebuild, no release.
- GIF requests use HTTP/1.1: KLIPY's edge was observed stalling HTTP/2 GETs for 15 s or more (the request then hit the 10 s timeout) while HTTP/1.1 answers in under half a second.
- GIF error messages no longer echo the request URL, which contained the API key. Network problems, a missing key and a rejected key each get a localized message with a Retry button.

### ✨ New

- `[gif]` section in `config.toml`: `api_key` (use your own KLIPY key), `base_url` (proxy), `provider_url` (forks). `KLIPY_API_KEY` in the environment works like `api_key`.

### 🔧 Build / CI

- The `KLIPY_API_KEY` repository secret, the `klipy.key` file and the key-embedding `build.rs` are gone; CI no longer needs the secret to release. The Lint job validates `gif-provider.json` instead.
- Unit tests for the GIF provider resolution (download, cache, rotation retry, throttling, offline fallback, error redaction) against a local mock server, plus an opt-in live test against KLIPY (`cargo test -p linvclip-ui -- --ignored`).
- Webview CSP `img-src` allows any `https:` host so a change of KLIPY's CDN does not need a release either.

## [3.3.1] - 2026-09-23

### 🐛 Fixed

- *Check for Updates* no longer depends on the GitHub REST API, whose 60 requests/hour limit is shared by everyone behind the same public IP and produced a "GitHub API error: 403" on shared networks. The app now reads the release's update manifest from GitHub's CDN first (no rate limit) and only falls back to the API if that is unavailable. The manifest carries a `linux-x86_64` entry for the `.deb` for this purpose.

### 🔧 Build / CI

- Unit tests for the version comparison and `SHA256SUMS` lookup used by the updater.

## [3.3.0] - 2026-09-23

### ✨ New

- **In-app updates now work end to end.** Windows builds are signed with the project's updater key and the release carries `update-windows-x86_64.json`, so *Check for Updates* → *Download Now* downloads, verifies, installs (passive installer) and relaunches the app. Linux keeps the `.deb` flow (download → *Install Now* → pkexec) and now verifies the package against the release `SHA256SUMS` first; Windows falls back to the same checksum-verified installer download if the signed manifest is ever unavailable.
- Release notes are shown in the update dialog on both platforms.

### 🐛 Fixed

- GIF tab works in the Windows installer: the Windows build job never received the KLIPY key, so every published `.exe` had GIF search disabled.
- Windows installer/updater: the NSIS hooks used macro names Tauri never runs, so nothing in them applied. They now stop `clipd.exe` before files are replaced (a running daemon blocked updates), keep autostart and clipboard history across updates, and respect the uninstaller's "delete app data" choice for clipd's data.
- Update check has a 15 s timeout instead of hanging on a stalled connection, treats pre-release versions correctly, and only offers the `.deb` on systems that have `dpkg` (others get *Visit GitHub*).

### 🔧 Build / CI

- Tag builds fail early when `KLIPY_API_KEY` or `TAURI_SIGNING_PRIVATE_KEY` is missing, and the release job refuses to publish without a signed installer whose version matches the tag — a release can no longer silently ship without update support.
- `CONTRIBUTING.md` documents the updater signing key and why it must not be rotated casually.

## [3.2.1] - 2026-09-23

### 🐛 Fixed

- GIF tab no longer sits on a permanent spinner: a failed categories request now shows an error with a Retry button, and a build without a KLIPY key shows a localized "GIF search is unavailable" message instead of the raw `gif_api_key_missing` code
- GIF search no longer refetches page 1 in a loop after every response (one request per 300 ms keystroke pause; stale responses are discarded; infinite scroll appends one page at a time)
- KLIPY requests time out after 10 s instead of hanging

### 🔧 Build / CI

- The KLIPY app key can be supplied via the `KLIPY_API_KEY` environment variable (CI secret); `klipy.key` remains the local-dev fallback, and `cargo` now warns when a build has no key
- Frontend ESLint + Vitest gates (`npm run lint`, `npm test`) run in the Lint job and `make ci`

## [3.2.0] - 2026-09-23

### ✨ New

- First official Windows build: NSIS installer (`LinVClipBoard_3.2.0_x64-setup.exe`) published to Releases, with `clipd`/`clipctl` bundled
- Windows auto-update feed (`update-windows-x86_64.json`) for the Tauri updater
- winget, Scoop, and Chocolatey manifests point at the real 3.2.0 downloads
- One-line Linux installer (`curl …/install.sh | bash`) with checksum verification, plus a jsDelivr mirror
- Interactive release pilot (`make release`): prompts, live CI watch, asset upload

### 🐛 Fixed

- CI green on every job (lint, Linux + Windows tests, daemon matrix, UI, Windows build) after months red
- Windows platform layer compiles: clipboard/input/monitor type errors fixed
- README install instructions rewritten (correct hotkey `Ctrl+/`, real asset names, verified emoji count)

### 🔧 Changed

- Linux packaging optimized: `.deb` declares real `Depends`, `.rpm` + portable tarball + `SHA256SUMS` shipped together
- Release binaries no longer stored in git — CI publishes them on tag
- `Cargo.lock` committed and `--locked`/`npm ci` enforced for reproducible builds

## [3.1.0] - 2026-09-22

### Distribution (new)

- Linux release set: `linvclipboard_3.1.0-1_amd64.deb` (with real `Depends`),
  `linvclipboard-3.1.0-1.x86_64.rpm`, portable
  `linvclipboard-3.1.0-linux-x86_64.tar.gz`, plus `SHA256SUMS`.
- `.deb` contents: `clipd`, `clipctl`, `linvclip-ui`, systemd user units,
  `apply-update` helper with polkit policy, man pages, shell completions,
  AppStream metainfo, icons.

### Repository hygiene

- Single version source synced to 3.1.0 (`Cargo.toml` workspace,
  `package.json`, `tauri.conf.json`, RPM spec, PKGBUILD, winget/scoop/
  Chocolatey manifests).
- Release binaries are no longer stored in git (`dist/` and
  `src-tauri/binaries/` are now ignored; CI publishes them on tag).
- `Cargo.lock` is committed for reproducible builds.
- Windows NSIS hook scripts (`windows/hooks/*.nsh`) are committed so a clean
  clone can bundle.
- Correct repo owner (`DreamerX00`) in all publish manifests.

### Docs

- README install section rewritten for the 3.1.0 assets with checksum
  verification, correct default shortcut (`Ctrl+/`), and an honest Windows
  note. Added `docs/INSTALL.md`, `CONTRIBUTING.md`, `SECURITY.md`, `LICENSE`.
