# Contributing

## Quick start

```bash
git clone https://github.com/DreamerX00/LinVClipBoard.git
cd LinVClipBoard
make deb   # builds everything, then packaging/build-deb.sh
```

System dependencies are listed in `README.md` and installed by the composite
action `.github/actions/linux-deps` — if you add one, update both places.

## Rules that keep releases working

1. **Versions are synced, never hand-drifted.** Bump together:
   `Cargo.toml` (`[workspace.package]`), `crates/linvclip-ui/package.json`,
   `crates/linvclip-ui/src-tauri/tauri.conf.json`, `packaging/PKGBUILD`,
   `packaging/linvclipboard.spec`, and `windows/publish/*`. (`build-deb.sh`
   reads the version from the workspace `Cargo.toml`.) Then run
   `cargo update --workspace` so `Cargo.lock` picks up the new crate versions
   — CI builds with `--locked` and fails on a stale lockfile.
2. **Lockfiles are committed and authoritative.** After editing
   `package.json` run `npm install` and commit `package-lock.json`
   (`npm ci` in CI refuses an out-of-sync lockfile). After editing a
   `Cargo.toml` dependency, commit the resulting `Cargo.lock` change.
3. **Tauri npm packages and Rust crates stay on the same minor.** The Tauri
   CLI aborts `tauri build` when e.g. `@tauri-apps/api` 2.11 meets `tauri`
   2.10. `package.json` pins `@tauri-apps/*` with `~` ranges for that reason;
   when you bump `tauri`/`tauri-plugin-*` in `Cargo.toml`, bump the matching
   `~` range and re-run `npm install`.
4. **The Rust toolchain is pinned** in `rust-toolchain.toml` so CI and local
   builds share one compiler. Bump it deliberately and run `make ci` first —
   new stable releases add clippy lints.
5. **Never commit binaries or generated files.** `dist/`, `*.exe`,
   `src-tauri/resources/*.exe` and `src-tauri/gen/schemas/` are gitignored.
   Release artifacts are produced by the CI `release` job when a `v*` tag is
   pushed (see "Cutting a release" below).
6. **Run the gates before pushing:** `make ci` — builds the frontend, runs
   `npm run lint && npm test` in `crates/linvclip-ui`, then the same
   `cargo fmt`, `cargo clippy --all-targets -D warnings` and `cargo test`
   invocations as the Lint/Test jobs in `.github/workflows/ci.yml`. Windows-only code is compiled and tested by the
   `windows-2025` jobs on the PR.
7. Update `CHANGELOG.md` for user-visible changes.

## GIF search: the KLIPY key lives in `gif-provider.json`

GIF search talks to [KLIPY](https://klipy.com). The app key is **not compiled
in**. Every installed app newer than 3.3.1 downloads
[`gif-provider.json`](gif-provider.json) from the `main` branch the first time
the GIF tab is opened, caches it for 6 hours, and reads the key and API base
URL from it (`crates/linvclip-ui/src-tauri/src/gif.rs`).

**To rotate the key:** edit `api_key` in `gif-provider.json`, commit to `main`.
That is the whole procedure — no rebuild, no release, no secret to update.
Installed apps pick the new key up on their next GIF request: when KLIPY
rejects the old key the app re-downloads the file immediately and retries
(at most once a minute), so the rotation is invisible to users.

Details worth knowing:

- The file is fetched from `raw.githubusercontent.com` with jsDelivr as a
  mirror (same as `install.sh`). If neither is reachable the last downloaded
  copy is used, however old.
- Empty `api_key` → the GIF tab shows "no API key is configured yet" (error
  code `gif_api_key_missing`); a rejected key → `gif_api_key_invalid`; no
  network → `gif_network_error`. `GifPicker.jsx` maps these codes to the
  localized strings; anything else is shown verbatim, and the backend never
  puts a URL in an error (the URL contains the key).
- The Lint job checks that `gif-provider.json` is valid JSON and warns when
  `api_key` is empty. Keep the file valid: a typo breaks GIF search for every
  installed copy within hours.
- Yes, the key is public. It always was — a KLIPY app key is a client-side
  key (like Giphy/Tenor keys), and the old XOR "obfuscation" in the binary
  was reversible with the pad that sat next to it. KLIPY rate-limits and
  revokes per key; rotating is now a one-line commit.
- Users and forks can override everything in `config.toml`:

  ```toml
  [gif]
  api_key = "your-own-klipy-key"          # skips gif-provider.json entirely
  base_url = "https://api.klipy.com/api/v1" # or a proxy
  provider_url = "https://…/gif-provider.json" # forks: your own copy
  ```

  `KLIPY_API_KEY` in the environment works like `api_key` (handy when testing
  a new key before committing it). Requests go out over HTTP/1.1 on purpose:
  KLIPY's edge has been seen to stall HTTP/2 GETs for 15 s and more.

## In-app updates: the signing key

"Check for Updates" (Settings → About) works differently per platform:

- **Windows** uses `tauri-plugin-updater`. It fetches
  `update-windows-x86_64.json` from the latest release (the endpoint in
  `tauri.conf.json` → `plugins.updater`), verifies the installer's minisign
  signature against the `pubkey` there, then runs the NSIS installer in
  passive mode (`/P /UPDATE /R`: progress bar only, keep autostart and data,
  relaunch). If the manifest cannot be fetched it falls back to the Linux
  path below.
- **Linux** (and the Windows fallback) reads the latest release from the
  GitHub API, downloads the `.deb`/`-setup.exe` to `~/Downloads`, verifies
  its SHA-256 against the release's `SHA256SUMS`, and installs it (`pkexec
  dpkg -i` on Linux). Builds on systems without `dpkg` get "Visit GitHub"
  only.

The `.exe.sig` and the manifest are produced by the CI `build-windows` and
`release` jobs from two repository secrets:

| Secret | Value |
|---|---|
| `TAURI_SIGNING_PRIVATE_KEY` | contents of the private key file generated by `npx tauri signer generate` |
| `TAURI_SIGNING_PRIVATE_KEY_PASSWORD` | its password |

The matching public key is `plugins.updater.pubkey` in `tauri.conf.json`.
**Do not rotate the key casually**: every installed build only trusts the
pubkey it was compiled with, so a new key means users on older versions can
no longer verify — and therefore no longer auto-install — updates (they still
get the "update available" prompt via the GitHub API fallback). Keep the
private key backed up outside the repo. Tag builds fail early when either
secret is missing; pushes to `main` and PRs build unsigned.

## Frontend lint and tests

`crates/linvclip-ui` has ESLint and Vitest gates alongside the Rust ones:

```bash
cd crates/linvclip-ui
npm run lint   # eslint . (flat config in eslint.config.js)
npm test       # vitest run — *.test.{js,jsx} under src/, jsdom environment
```

Tauri's `invoke` is mocked in `src/test/setup.js`; component tests stub it per
test. The Lint job in CI runs both after `npm ci`.

## Cutting a release

```bash
make release        # = scripts/release.sh
```

The script is interactive: it asks for the version (suggesting the next
patch/minor/major), a headline, and the release notes (opens `$EDITOR` with a
template), then shows a plan and, on confirmation:

1. bumps every file from rule 1 above plus `README.md`, `docs/INSTALL.md` and
   `SECURITY.md`, re-syncs `Cargo.lock`/`package-lock.json`, and adds a
   `## [X.Y.Z] - date` section with your notes to `CHANGELOG.md`;
2. commits `Release vX.Y.Z`, creates an annotated tag and pushes both;
3. builds the artifacts — on GitHub Actions (default; the Windows `.exe` is
   built on a real Windows runner and you watch the jobs live), locally
   (`.deb` + `.tar.gz`, plus the `.exe` when `cargo-xwin` and `makensis` are
   installed), or both;
4. publishes the GitHub release with your notes, GitHub's generated
   "What's Changed" list, the `.deb`, `.tar.gz`, `.exe`, `.exe.sig`,
   `update-windows-x86_64.json` and `SHA256SUMS`. (Local mode does not
   produce the `.sig`/manifest pair itself; the CI run for the pushed tag
   adds them to the release.)

`scripts/release.sh --dry-run` walks through everything without changing
anything; `--help` lists the flags for non-interactive use. Everything up to
the push can be rolled back from the script if a step fails. The release
body on a tag push always comes from the matching `CHANGELOG.md` section
(`packaging/release-notes.sh`), so keep that section accurate.

## Windows-only Tauri config

`tauri.conf.json` holds only cross-platform settings. Everything that needs
`clipd.exe`/`clipctl.exe` (bundle resources, NSIS target, updater artifacts)
lives in `tauri.windows.conf.json`, which Tauri merges in only when the build
target is Windows. Keep it that way — `tauri-build` validates
`bundle.resources` at compile time, so listing `.exe` files in the base config
breaks every Linux job with "resource path doesn't exist".

The main window entry (`app.windows[0]`) is repeated in
`tauri.windows.conf.json`, because the merge replaces arrays instead of merging
them. On Windows the window is opaque (`transparent: false`, `shadow: true`):
with a transparent WebView2, Chromium cannot render ClearType text and the UI
looks blurry, while the system draws the rounded corners and shadow itself.
When you change a window setting, change it in both files.

## Running a development copy next to an installed one

Set `LINVCLIP_INSTANCE` to any short name and the daemon, CLI and UI use
their own config directory, data directory and IPC endpoint
(`~/.config/linvclip-<name>`, `~/.local/share/linvclip-<name>`,
`$XDG_RUNTIME_DIR/linvclip-<name>.sock`; on Windows `LinVClipBoard-<name>`
directories and pipe). Nothing is shared with the installed copy: not the
history, not the socket, not the GNOME keybinding entry.

```bash
export LINVCLIP_INSTANCE=dev
cargo run -p clipd &                 # daemon for this instance only
cargo run -p clipctl -- status
cd crates/linvclip-ui && npx tauri dev
```

`cargo run -p clipd --example clipset -- text "hello"` (also `html`, `image`,
`files`) plays the part of another application copying something, which is
handy for exercising capture without touching your own clipboard workflow.

To look at the interface without a Tauri window, run
`npx vite --port 14731 --strictPort` in `crates/linvclip-ui` and open
`http://localhost:14731/dev/preview.html`: it loads the real app against
`dev/mock-tauri.js`, a stand-in for the backend with sample history.

## Where the platform differences live

| Concern | Linux | Windows |
|:--------|:------|:--------|
| Clipboard read/write | `arboard` (+ `wl-clipboard-rs` for HTML/files on wlroots) — `crates/clipd/src/clipboard.rs` | `arboard` — same file |
| "Did the clipboard change?" | XFixes on X11 and GNOME, polling elsewhere — `crates/platform/src/unix/watcher.rs` | clipboard sequence number — `crates/platform/src/windows/watcher.rs` |
| IPC | Unix socket | named pipe — both in `crates/shared/src/ipc.rs` |
| Global shortcut | GNOME custom keybinding, X11 hotkey, or `linvclip-ui --toggle` bound by hand — `src-tauri/src/shortcut.rs` | low-level keyboard hook for Win-key combos, `RegisterHotKey` otherwise — `crates/platform/src/windows/hotkey.rs` |
| Paste into the previous app | `wtype` / `xdotool` / `ydotool` when available | `SetForegroundWindow` + `SendInput` |

The capture loop (`monitor.rs`) and the request handlers (`server.rs`) are
shared by both platforms — a feature added there works on both. Run
`cargo check --target x86_64-pc-windows-msvc -p platform` on Linux to
type-check the Windows-only code without a Windows SDK.
