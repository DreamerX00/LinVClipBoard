/**
 * Dev-only mock of the Tauri IPC, so the UI can be rendered in a plain browser
 * (headless Chrome screenshots, layout work) without the Rust backend.
 *
 * Loaded by dev/preview.html before the app bundle. Never part of the
 * production build: Vite only bundles what index.html references.
 *
 * URL parameters (all optional):
 *   theme=dark|light|catppuccin-latte|…   ui.theme in the mock config
 *   accent=%23f472b6                       ui.accent_color
 *   morph=glass|clay|neu|…                 ui.morphism (surface style)
 *   zoom=80|100|150                        ui.zoom
 *   lang=en|pt|ja|hi                       ui.language
 *   os=linux|windows                       get_platform_info().os
 *   daemon=off                             item commands reject, daemon_status says stopped
 *   empty=1                                history is empty
 *   slow=<ms>                              delay every item fetch
 *   shortcut=fail                          set_shortcut reports registered:false
 *
 * `window.__MOCK__` exposes the live state for scripted scenarios:
 *   calls            – [{cmd, args}] in call order
 *   emit(event, payload)
 *   setDaemon(bool), setItems(array), state
 */

const params = new URLSearchParams(location.search);
const NOW = Date.now();
const MIN = 60_000;
const HOUR = 60 * MIN;
const DAY = 24 * HOUR;

/* ── fixtures ─────────────────────────────────────────────────────────── */

function makePng(maxSize, seed = 0) {
    const w = 640, h = 400;
    const scale = maxSize ? Math.min(1, maxSize / Math.max(w, h)) : 1;
    const c = document.createElement("canvas");
    c.width = Math.round(w * scale);
    c.height = Math.round(h * scale);
    const g = c.getContext("2d");
    const grad = g.createLinearGradient(0, 0, c.width, c.height);
    grad.addColorStop(0, ["#6366f1", "#0ea5e9", "#f97316"][seed % 3]);
    grad.addColorStop(1, ["#ec4899", "#22c55e", "#facc15"][seed % 3]);
    g.fillStyle = grad;
    g.fillRect(0, 0, c.width, c.height);
    g.fillStyle = "rgba(255,255,255,.85)";
    g.font = `${Math.round(c.height / 6)}px sans-serif`;
    g.fillText(`${c.width}×${c.height}`, c.width * 0.08, c.height * 0.55);
    return c.toDataURL("image/png");
}

function svgTile(label, hue) {
    const svg = `<svg xmlns="http://www.w3.org/2000/svg" width="200" height="140"><rect width="200" height="140" fill="hsl(${hue},65%,45%)"/><circle cx="150" cy="40" r="26" fill="hsl(${hue + 40},80%,65%)"/><text x="14" y="120" font-family="sans-serif" font-size="20" fill="#fff">${label}</text></svg>`;
    return "data:image/svg+xml;utf8," + encodeURIComponent(svg);
}

const LONG_TEXT = `Meeting notes — platform sync

1. The Windows overlay opens but shows nothing when the daemon pipe is not reachable.
2. Paste should return focus to the previous application before sending Ctrl+V.
3. Thumbnails must be downscaled; full-size base64 stalls the list.

Action items:
- rewrite the IPC client with reconnect + timeout
- add a visible offline state with a Start button
- cache thumbnails by item id`;

const CODE = `export async function fetchItems(offset = 0, limit = 30) {
    const result = await invoke("get_items", { offset, limit });
    if (!result) throw new Error("daemon unreachable");
    return result.items.filter((item) => !item.deleted);
}`;

const UNBROKEN = "aVeryLongUnbrokenStringWithoutAnySpacesThatMustWrapOrEllipsizeInsteadOfOverflowingTheWindow_0123456789_ABCDEFGHIJKLMNOPQRSTUVWXYZ_abcdefghijklmnopqrstuvwxyz_0123456789";

function buildItems() {
    const base = [
        { content_type: "plain_text", text: "Remember to renew the domain before Friday", pinned: true, tags: ["todo"], age: 3 * DAY },
        { content_type: "plain_text", text: "ssh deploy@build-03.internal -p 2222", pinned: true, tags: ["ops", "ssh"], age: 9 * DAY },
        { content_type: "plain_text", text: "Quick reply: sounds good, see you at 3pm", age: 20_000 },
        { content_type: "uri", text: "https://github.com/DreamerX00/LinVClipBoard/releases/latest", age: 4 * MIN },
        { content_type: "plain_text", text: CODE, age: 11 * MIN },
        { content_type: "image", text: "640×400 PNG", content: "/blobs/shot-1.png", age: 25 * MIN },
        { content_type: "plain_text", text: "api_demo_000000000000000000000000", age: 40 * MIN },
        { content_type: "html", text: "<h2>Quarterly report</h2><p>Revenue grew <b>12%</b> quarter over quarter.</p>", age: 70 * MIN },
        { content_type: "files", text: "3 files", content: JSON.stringify(["/home/user/Documents/report-final.pdf", "/home/user/Pictures/diagram.png", "/home/user/notes.md"]), age: 2 * HOUR },
        { content_type: "plain_text", text: LONG_TEXT, age: 3 * HOUR },
        { content_type: "plain_text", text: UNBROKEN, age: 4 * HOUR },
        { content_type: "plain_text", text: "{\"name\":\"linvclip\",\"version\":\"3.3.2\",\"features\":[\"tags\",\"ocr\"]}", tags: ["json"], age: 5 * HOUR },
        { content_type: "plain_text", text: "Contact: maria.silva@example.com or +1 415 555 0134", age: 6 * HOUR },
        { content_type: "plain_text", text: "Brand colour is #6366f1, hover #818cf8", age: 7 * HOUR },
        { content_type: "image", text: "640×400 PNG", content: "/blobs/shot-2.png", tags: ["design"], age: 26 * HOUR },
        { content_type: "uri", text: "https://docs.rs/tauri/latest/tauri/struct.WebviewWindow.html#method.set_focus", age: 27 * HOUR },
        { content_type: "plain_text", text: "# Release checklist\n\n- **bump** version\n- update [changelog](CHANGELOG.md)\n- tag and push", age: 28 * HOUR },
        { content_type: "plain_text", text: "4242 4242 4242 4242", age: 30 * HOUR },
        { content_type: "rich_text", text: "Formatted paragraph copied from a document editor", age: 2 * DAY },
        { content_type: "plain_text", text: "192.168.1.42", age: 2 * DAY + HOUR },
    ];
    const filler = [
        "git rebase --onto main feature~3 feature",
        "The quick brown fox jumps over the lazy dog",
        "npm run build && npm test",
        "Olá! Você pode revisar o PR quando tiver um tempo?",
        "クリップボードの履歴",
        "SELECT id, content FROM clipboard_items ORDER BY created_at DESC LIMIT 30;",
        "TODO: write tests for the keyboard handler",
        "/usr/local/share/applications",
    ];
    const items = base.map((b, i) => item(i, b));
    for (let i = items.length; i < 62; i++) {
        items.push(item(i, {
            content_type: "plain_text",
            text: `${filler[i % filler.length]} (#${i})`,
            age: 3 * DAY + (i - base.length) * 5 * HOUR,
        }));
    }
    return items;
}

function item(i, { content_type, text, content, pinned = false, tags = [], age }) {
    return {
        id: `item-${String(i).padStart(3, "0")}`,
        content_type,
        content: content ?? text,
        preview_text: text,
        created_at: new Date(NOW - age).toISOString(),
        pinned,
        app_source: null,
        checksum: `chk${i}`,
        size_bytes: (content ?? text).length,
        tags: JSON.stringify(tags),
    };
}

const SNIPPETS = [
    { id: "s1", name: "Email greeting", content: "Hello {{name}},\n\nThanks for reaching out about {{topic}}.", folder: "Email", abbreviation: "/greet", variables: "[]", use_count: 12 },
    { id: "s2", name: "Signature", content: "Best regards,\nAkash", folder: "Email", abbreviation: "/sig", variables: "[]", use_count: 4 },
    { id: "s3", name: "Git: amend without editing the commit message", content: "git commit --amend --no-edit", folder: "Dev", abbreviation: "", variables: "[]", use_count: 0 },
    { id: "s4", name: "Lorem", content: "Lorem ipsum dolor sit amet, consectetur adipiscing elit, sed do eiusmod tempor incididunt ut labore et dolore magna aliqua.", folder: "", abbreviation: "/lorem", variables: "[]", use_count: 1 },
];

const GIF_CATEGORIES = ["Happy", "Thumbs up", "Cats", "Dogs", "Facepalm", "Applause", "Dance", "Coffee"].map((c, i) => ({
    category: c,
    query: c.toLowerCase(),
    preview_url: svgTile(c, i * 45),
}));

const RELEASE_NOTES = `## What's new
- **Global shortcut** can be recorded in Settings
- Overlay returns focus to the previous app before pasting
- Thumbnails are downscaled

### Fixes
- \`Enter\` no longer acts on a hidden list
- Daemon-offline state is visible`;

/* ── mutable state ────────────────────────────────────────────────────── */

const state = {
    daemonRunning: params.get("daemon") !== "off",
    items: params.get("empty") ? [] : buildItems(),
    slow: parseInt(params.get("slow") || "0", 10),
    snippets: SNIPPETS.slice(),
    shortcut: "Ctrl+/",
    launchAtStartup: false,
    config: {
        daemon: { poll_interval_ms: 250, log_level: "info" },
        security: { blacklisted_apps: ["keepassxc"], incognito: false, sensitive_expiry_minutes: 0, clear_after_paste: false },
        ui: {
            theme: params.get("theme") || "dark",
            window_width: 420,
            window_height: 520,
            shortcut: "Ctrl+/",
            language: params.get("lang") || "en",
            zoom: parseInt(params.get("zoom") || "100", 10),
            window_position: "mouse",
            accent_color: params.get("accent") || "auto",
            morphism: params.get("morph") || "none",
            tray_items: 5,
            hide_on_blur: true,
            auto_paste: true,
        },
        storage: { max_items: 10000, expiry_days: 30, max_item_size_bytes: 52428800 },
        features: { auto_ocr: false, smart_paste: true, redact_sensitive: true },
        gif: {},
        some_future_field: { keep: "me" },
    },
};

const calls = [];
const callbacks = new Map();
const listeners = new Map(); // event -> Map<eventId, callbackId>
let nextId = 1;

const sleep = (ms) => new Promise((r) => setTimeout(r, ms));
const os = params.get("os") || "linux";

function requireDaemon() {
    if (!state.daemonRunning) throw "Failed to connect to daemon: connection refused (os error 111)";
}

function page(list, offset, limit) {
    return { items: list.slice(offset, offset + limit), total: list.length };
}

function sorted() {
    return state.items.slice().sort((a, b) => (b.pinned - a.pinned) || (a.created_at < b.created_at ? 1 : -1));
}

function findItem(id) {
    const it = state.items.find((i) => i.id === id);
    if (!it) throw `item ${id} not found`;
    return it;
}

function shortcutStatus() {
    const fail = params.get("shortcut") === "fail";
    return {
        shortcut: state.shortcut,
        registered: !fail,
        method: os === "windows" ? "low-level keyboard hook" : "global-shortcut plugin",
        message: fail ? `Could not register ${state.shortcut}: already in use by another application.` : null,
    };
}

const handlers = {
    /* items */
    async get_items({ offset, limit }) { if (state.slow) await sleep(state.slow); requireDaemon(); return page(sorted(), offset, limit); },
    async search_items({ query, offset, limit }) {
        if (state.slow) await sleep(state.slow);
        requireDaemon();
        const q = query.toLowerCase();
        return page(sorted().filter((i) => i.preview_text.toLowerCase().includes(q)), offset, limit);
    },
    async search_items_regex({ pattern, offset, limit }) {
        requireDaemon();
        let re;
        try { re = new RegExp(pattern, "i"); } catch (e) { throw `Invalid regex: ${e.message}`; }
        return page(sorted().filter((i) => re.test(i.preview_text)), offset, limit);
    },
    get_status() { requireDaemon(); return { uptime_secs: 4242, total_items: state.items.length, db_size_bytes: 1 << 20 }; },
    paste_item({ id }) { requireDaemon(); findItem(id); return "ok"; },
    paste_as_plain_text() { requireDaemon(); return "ok"; },
    paste_raw_text() { return "ok"; },
    type_text() { return "typed"; },
    pin_item({ id }) { requireDaemon(); const it = findItem(id); it.pinned = !it.pinned; return { ...it }; },
    delete_item({ id }) { requireDaemon(); state.items = state.items.filter((i) => i.id !== id); return "ok"; },
    bulk_delete({ ids }) { requireDaemon(); state.items = state.items.filter((i) => !ids.includes(i.id)); return "ok"; },
    bulk_pin({ ids, pinned }) { requireDaemon(); state.items.forEach((i) => { if (ids.includes(i.id)) i.pinned = pinned; }); return "ok"; },
    clear_all() { requireDaemon(); state.items = state.items.filter((i) => i.pinned); return "ok"; },
    add_tag({ id, tag }) { const it = findItem(id); it.tags = JSON.stringify([...new Set([...JSON.parse(it.tags), tag])]); return { ...it }; },
    remove_tag({ id, tag }) { const it = findItem(id); it.tags = JSON.stringify(JSON.parse(it.tags).filter((t) => t !== tag)); return { ...it }; },
    update_preview_text({ id, previewText }) { const it = findItem(id); it.preview_text = previewText; return { ...it }; },
    async get_image_base64({ path, maxSize }) { await sleep(60); return makePng(maxSize, path.includes("2") ? 1 : 0); },
    async extract_text_from_image() { await sleep(300); return "Text recognised in the image"; },

    /* overlay lifecycle */
    finish_paste() { return state.config.ui.auto_paste ? "pasted" : "copied"; },
    hide_overlay() { return null; },
    set_overlay_pinned() { return null; },

    /* daemon */
    daemon_status() {
        return { running: state.daemonRunning, message: state.daemonRunning ? null : "clipd is not running (pipe \\\\.\\pipe\\linvclip not found)" };
    },
    async start_daemon() { await sleep(600); state.daemonRunning = true; return { running: true, message: null }; },

    /* platform + shortcut */
    get_platform_info() { return { os, session: os === "linux" ? "wayland" : "", default_shortcut: os === "windows" ? "Super+V" : "Ctrl+/" }; },
    get_shortcut_status() { return shortcutStatus(); },
    set_shortcut({ shortcut }) {
        if (!/^((Ctrl|Alt|Shift|Super)\+)+([A-Z0-9]|F\d{1,2}|Space|[^\sA-Za-z0-9])$/.test(shortcut)) throw `Cannot parse shortcut "${shortcut}"`;
        state.shortcut = shortcut;
        state.config.ui.shortcut = shortcut;
        return shortcutStatus();
    },
    is_launch_at_startup_enabled() { return state.launchAtStartup; },
    set_launch_at_startup({ enabled }) { state.launchAtStartup = enabled; return null; },

    /* config */
    get_config() { return structuredClone(state.config); },
    save_config({ config }) { state.config = structuredClone(config); return "ok"; },
    get_app_version() { return "3.3.2"; },

    /* updates */
    async check_for_updates() {
        await sleep(300);
        return {
            has_update: params.get("update") !== "none",
            current_version: "3.3.2",
            latest_version: "3.4.0",
            release_url: "https://github.com/DreamerX00/LinVClipBoard/releases/tag/v3.4.0",
            release_notes: RELEASE_NOTES,
            download_url: "https://example.test/linvclipboard_3.4.0_amd64.deb",
            checksum_url: "",
        };
    },
    check_for_updates_via_plugin() { return handlers.check_for_updates(); },
    async download_update() {
        for (const percent of [20, 55, 100]) {
            await sleep(150);
            emit("download-progress", { downloaded: percent * 180000, total: 18000000, percent });
        }
        return "/tmp/linvclipboard_3.4.0_amd64.deb";
    },
    install_update() { return "ok"; },
    install_update_via_plugin() { throw "updater_unavailable"; },

    /* snippets */
    list_snippets({ folder }) { return state.snippets.filter((s) => !folder || s.folder === folder); },
    search_snippets({ query }) { const q = query.toLowerCase(); return state.snippets.filter((s) => (s.name + s.content).toLowerCase().includes(q)); },
    create_snippet(args) { state.snippets.push({ id: `s${Date.now()}`, use_count: 0, ...args }); return "ok"; },
    update_snippet({ id, ...rest }) { Object.assign(state.snippets.find((s) => s.id === id), rest); return "ok"; },
    delete_snippet({ id }) { state.snippets = state.snippets.filter((s) => s.id !== id); return "ok"; },
    use_snippet({ id }) { state.snippets.find((s) => s.id === id).use_count += 1; return "ok"; },

    /* gifs */
    fetch_gif_categories() { return GIF_CATEGORIES; },
    async fetch_gifs({ query, page: p, perPage }) {
        await sleep(80);
        return {
            page: p,
            has_next: p < 3,
            items: Array.from({ length: perPage }, (_, i) => ({
                id: `${query}-${p}-${i}`, slug: `${query}-${p}-${i}`, title: `${query} ${i + 1}`,
                preview_url: svgTile(`${query} ${i + 1}`, (i * 37 + p * 90) % 360),
                gif_url: "https://example.test/x.gif", width: 200, height: 140,
            })),
        };
    },
    copy_gif() { return "ok"; },
    register_gif_share() { return "ok"; },

    /* misc tools */
    generate_qr_code() { return svgTile("QR", 230); },
    highlight_code({ code }) {
        const esc = code.replace(/&/g, "&amp;").replace(/</g, "&lt;");
        return `<pre class="sh-code">${esc.replace(/\b(export|async|function|const|await|return|if|throw|new)\b/g, '<span style="color:#c678dd">$1</span>')}</pre>`;
    },
    detect_language() { return "JavaScript"; },
    async fetch_link_preview({ url }) {
        await sleep(100);
        return { title: "LinVClipBoard releases", description: "A Win+V style clipboard history for Linux and Windows.", image: svgTile("preview", 200), site_name: new URL(url).hostname, favicon: null };
    },
    convert_json_to_yaml({ jsonText }) { return jsonText; },
    convert_yaml_to_json({ yamlText }) { return yamlText; },
    convert_json_to_toml({ jsonText }) { return jsonText; },
    convert_toml_to_json({ tomlText }) { return tomlText; },

    /* Tauri plugins */
    "plugin:event|listen"({ event, handler }) {
        const id = nextId++;
        if (!listeners.has(event)) listeners.set(event, new Map());
        listeners.get(event).set(id, handler);
        return id;
    },
    "plugin:event|unlisten"({ event, eventId }) { listeners.get(event)?.delete(eventId); return null; },
    "plugin:window|scale_factor"() { return 1; },
    "plugin:window|inner_size"() { return { width: window.innerWidth, height: window.innerHeight }; },
    "plugin:shell|open"() { return null; },
};

function emit(event, payload) {
    for (const [id, cb] of listeners.get(event) ?? []) {
        callbacks.get(cb)?.({ event, id, payload });
    }
}

window.__TAURI_INTERNALS__ = {
    metadata: { currentWindow: { label: "main" }, currentWebview: { windowLabel: "main", label: "main" } },
    transformCallback(callback) {
        const id = nextId++;
        callbacks.set(id, callback);
        return id;
    },
    unregisterCallback(id) { callbacks.delete(id); },
    convertFileSrc: (p) => p,
    async invoke(cmd, args = {}) {
        calls.push({ cmd, args });
        const handler = handlers[cmd];
        if (handler) return handler(args);
        if (cmd.startsWith("plugin:")) return null; // window/shell plugin no-ops
        throw `mock: unknown command ${cmd}`;
    },
};
window.__TAURI_EVENT_PLUGIN_INTERNALS__ = { unregisterListener() {} };

window.__MOCK__ = {
    state,
    calls,
    emit,
    setDaemon(running) { state.daemonRunning = running; },
    setItems(items) { state.items = items; },
};
