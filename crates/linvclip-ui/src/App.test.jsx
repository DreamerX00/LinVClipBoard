import { describe, it, expect, beforeEach } from "vitest";
import { render, screen, fireEvent, waitFor, act, within } from "@testing-library/react";
import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { I18nProvider } from "./i18n/index.jsx";
import { ConfigProvider } from "./contexts/ConfigContext.jsx";
import { KeybindingProvider } from "./contexts/KeybindingContext.jsx";
import { resetOverlayStore } from "./utils/overlayStore.js";
import { clearThumbnailCache } from "./utils/thumbnails.js";
import en from "./i18n/en.json";
import App from "./App.jsx";

/* ── fake backend ─────────────────────────────────────────────────────── */

const item = (id, content_type, text, extra = {}) => ({
    id, content_type, content: text, preview_text: text,
    created_at: new Date().toISOString(), pinned: false, tags: "[]", ...extra,
});

const ITEMS = [
    item("t1", "plain_text", "first text"),
    item("u1", "uri", "https://one.example/a"),
    item("t2", "plain_text", "second text"),
    item("u2", "uri", "https://two.example/b"),
    item("t3", "plain_text", "third text"),
];

const CONFIG = {
    daemon: { poll_interval_ms: 250, log_level: "info" },
    security: { blacklisted_apps: [], incognito: false },
    ui: { theme: "dark", window_width: 420, window_height: 520, zoom: 100, language: "en", accent_color: "auto", hide_on_blur: true, auto_paste: true },
    storage: { max_items: 100, expiry_days: 30, max_item_size_bytes: 1048576 },
    features: { smart_paste: false, redact_sensitive: true },
    future_field: { keep: true },
};

let backend;
let events;

function installBackend(overrides = {}) {
    backend = {
        items: ITEMS.slice(),
        daemonRunning: true,
        finishPaste: "pasted",
        ...overrides,
    };
    const page = (list, offset, limit) => ({ items: list.slice(offset, offset + limit), total: list.length });
    invoke.mockReset();
    invoke.mockImplementation((cmd, args = {}) => {
        const needDaemon = () => {
            if (!backend.daemonRunning) throw "Failed to connect to daemon";
        };
        try {
            switch (cmd) {
                case "get_items":
                    needDaemon();
                    return Promise.resolve(page(backend.items, args.offset, args.limit));
                case "search_items":
                    needDaemon();
                    return Promise.resolve(page(backend.items.filter((i) => i.preview_text.includes(args.query)), args.offset, args.limit));
                case "daemon_status":
                    return Promise.resolve({ running: backend.daemonRunning, message: backend.daemonRunning ? null : "clipd is not running" });
                case "start_daemon":
                    backend.daemonRunning = true;
                    return Promise.resolve({ running: true, message: null });
                case "get_config":
                    return Promise.resolve(structuredClone(backend.config ?? CONFIG));
                case "finish_paste":
                    return Promise.resolve(backend.finishPaste);
                case "type_text":
                    return Promise.resolve("typed");
                case "get_image_base64":
                    return Promise.resolve("data:image/png;base64,AAAA");
                case "get_shortcut_status":
                    return Promise.resolve({ shortcut: "Ctrl+/", registered: true, method: "plugin", message: null });
                case "get_platform_info":
                    return Promise.resolve({ os: "linux", session: "x11", default_shortcut: "Ctrl+/" });
                default:
                    return Promise.resolve(undefined);
            }
        } catch (err) {
            return Promise.reject(err);
        }
    });
    events = {};
    listen.mockReset();
    listen.mockImplementation((event, handler) => {
        events[event] = handler;
        return Promise.resolve(() => {});
    });
}

const calls = (cmd) => invoke.mock.calls.filter(([c]) => c === cmd).map(([, args]) => args);

function renderApp() {
    return render(
        <I18nProvider>
            <ConfigProvider>
                <KeybindingProvider>
                    <App />
                </KeybindingProvider>
            </ConfigProvider>
        </I18nProvider>
    );
}

const rows = () => screen.getAllByRole("option");
const selectedRow = () => rows().find((r) => r.getAttribute("aria-selected") === "true");
const search = () => screen.getByRole("searchbox");
const press = (key, init = {}) => fireEvent.keyDown(document.activeElement || document.body, { key, ...init });
const activeTab = () => screen.getAllByRole("tab").find((t) => t.getAttribute("aria-selected") === "true");

async function renderLoaded() {
    renderApp();
    await waitFor(() => expect(rows()).toHaveLength(ITEMS.length));
}

beforeEach(() => {
    resetOverlayStore();
    clearThumbnailCache();
    installBackend();
});

/* ── tests ────────────────────────────────────────────────────────────── */

describe("App – keyboard selection on a filtered list", () => {
    it("Enter pastes the item that is selected in the filtered view", async () => {
        await renderLoaded();
        fireEvent.click(screen.getByRole("radio", { name: en.filters.links }));
        await waitFor(() => expect(rows()).toHaveLength(2));

        press("ArrowDown");
        expect(selectedRow()).toHaveTextContent("two.example");
        press("Enter");

        await waitFor(() => expect(calls("paste_item")).toEqual([{ id: "u2" }]));
        await waitFor(() => expect(calls("finish_paste")).toHaveLength(1));
    });

    it("Delete acts on the filtered selection, never on the hidden unfiltered index", async () => {
        await renderLoaded();
        fireEvent.click(screen.getByRole("radio", { name: en.filters.links }));
        await waitFor(() => expect(rows()).toHaveLength(2));
        press("ArrowDown");
        press("Delete");
        await waitFor(() => expect(calls("delete_item")).toEqual([{ id: "u2" }]));
    });

    it("resets the selection to the first row when the filter or the search changes", async () => {
        await renderLoaded();
        press("ArrowDown");
        press("ArrowDown");
        expect(selectedRow()).toHaveTextContent("second text");

        fireEvent.click(screen.getByRole("radio", { name: en.filters.links }));
        await waitFor(() => expect(rows()).toHaveLength(2));
        expect(selectedRow()).toBe(rows()[0]);

        press("ArrowDown");
        fireEvent.change(search(), { target: { value: "one" } });
        await waitFor(() => expect(rows()).toHaveLength(1));
        expect(selectedRow()).toBe(rows()[0]);
    });

    it("clamps the selection when the list shrinks", async () => {
        await renderLoaded();
        press("End");
        await waitFor(() => expect(selectedRow()).toHaveTextContent("third text"));
        backend.items = ITEMS.slice(0, 2);
        await act(async () => { events["clipboard-updated"]?.({ payload: 2 }); });
        await waitFor(() => expect(rows()).toHaveLength(2));
        expect(selectedRow()).toBe(rows()[1]);
    });
});

describe("App – keys while the search box is focused", () => {
    it("focuses the search box on start and still drives the list with arrows and Enter", async () => {
        await renderLoaded();
        expect(document.activeElement).toBe(search());

        press("ArrowDown");
        press("ArrowDown");
        expect(selectedRow()).toHaveTextContent("second text");
        press("ArrowUp");
        expect(selectedRow()).toHaveTextContent("one.example");
        press("PageDown");
        expect(selectedRow()).toHaveTextContent("third text");

        press("Enter");
        await waitFor(() => expect(calls("paste_item")).toEqual([{ id: "t3" }]));
    });

    it("never fires single-letter bindings while typing", async () => {
        await renderLoaded();
        expect(document.activeElement).toBe(search());
        for (const key of ["p", "c", "2", "/"]) press(key);
        expect(calls("pin_item")).toHaveLength(0);
        expect(calls("paste_item")).toHaveLength(0);
        expect(activeTab()).toHaveAccessibleName(en.tabs.clipboard);
    });

    it("moves focus to the search box when a printable key is pressed elsewhere", async () => {
        await renderLoaded();
        search().blur();
        expect(document.activeElement).not.toBe(search());
        const event = new KeyboardEvent("keydown", { key: "x", bubbles: true, cancelable: true });
        document.body.dispatchEvent(event);
        expect(document.activeElement).toBe(search());
        expect(event.defaultPrevented).toBe(false); // the character must still be typed
    });

    it("Escape clears the search first, then hides the overlay through hide_overlay", async () => {
        await renderLoaded();
        fireEvent.change(search(), { target: { value: "first" } });
        press("Escape");
        expect(search()).toHaveValue("");
        expect(calls("hide_overlay")).toHaveLength(0);
        press("Escape");
        await waitFor(() => expect(calls("hide_overlay")).toHaveLength(1));
    });

    it("shows the 'copied' toast when the backend could not paste", async () => {
        installBackend({ finishPaste: "copied" });
        await renderLoaded();
        press("Enter");
        expect(await screen.findByText(en.clipboard.copied_press_paste)).toBeInTheDocument();
    });
});

describe("App – other tabs", () => {
    it("Ctrl+Tab cycles tabs and list actions never reach the hidden clipboard list", async () => {
        await renderLoaded();
        press("Tab", { ctrlKey: true });
        await waitFor(() => expect(activeTab()).toHaveAccessibleName(en.tabs.emojis));

        press("Delete");
        press("p");
        press("Enter");
        await waitFor(() => expect(calls("type_text")).toHaveLength(1)); // Enter picked an emoji
        expect(calls("delete_item")).toHaveLength(0);
        expect(calls("pin_item")).toHaveLength(0);
        expect(calls("paste_item")).toHaveLength(0);

        press("Tab", { ctrlKey: true, shiftKey: true });
        await waitFor(() => expect(activeTab()).toHaveAccessibleName(en.tabs.clipboard));
        press("6", { ctrlKey: true });
        await waitFor(() => expect(activeTab()).toHaveAccessibleName(en.tabs.colors));
        press("Enter");
        press("Delete");
        expect(calls("paste_item")).toHaveLength(0);
        expect(calls("delete_item")).toHaveLength(0);
    });
});

describe("App – daemon offline", () => {
    it("shows a distinct offline state with the daemon's message instead of an empty list", async () => {
        installBackend({ daemonRunning: false });
        renderApp();

        expect(await screen.findByText(en.daemon.offline_title)).toBeInTheDocument();
        expect(screen.getByText("clipd is not running")).toBeInTheDocument();
        expect(screen.queryByText(en.clipboard.empty_title)).not.toBeInTheDocument();
        expect(screen.getByRole("button", { name: new RegExp(en.daemon.start) })).toBeInTheDocument();
        expect(screen.getByRole("button", { name: new RegExp(en.daemon.retry) })).toBeInTheDocument();

        // Nothing to act on while offline.
        press("Enter");
        press("Delete");
        expect(calls("paste_item")).toHaveLength(0);
        expect(calls("delete_item")).toHaveLength(0);
    });

    it("Start launches the daemon and the list comes back", async () => {
        installBackend({ daemonRunning: false });
        renderApp();
        fireEvent.click(await screen.findByRole("button", { name: new RegExp(en.daemon.start) }));
        await waitFor(() => expect(rows()).toHaveLength(ITEMS.length));
        expect(calls("start_daemon")).toHaveLength(1);
        expect(screen.queryByText(en.daemon.offline_title)).not.toBeInTheDocument();
    });

    it("Retry recovers once the daemon is reachable again", async () => {
        installBackend({ daemonRunning: false });
        renderApp();
        const retry = await screen.findByRole("button", { name: new RegExp(en.daemon.retry) });
        backend.daemonRunning = true;
        fireEvent.click(retry);
        await waitFor(() => expect(rows()).toHaveLength(ITEMS.length));
    });

    it("falls back to the raw error when the backend has no daemon_status command", async () => {
        installBackend({ daemonRunning: false });
        const impl = invoke.getMockImplementation();
        invoke.mockImplementation((cmd, args) =>
            cmd === "daemon_status" ? Promise.reject("unknown command") : impl(cmd, args)
        );
        renderApp();
        expect(await screen.findByText(en.daemon.offline_title)).toBeInTheDocument();
        expect(screen.getByText("Failed to connect to daemon")).toBeInTheDocument();
    });

    it("tells an empty history and an empty search result apart from offline", async () => {
        installBackend({ items: [] });
        renderApp();
        expect(await screen.findByText(en.clipboard.empty_title)).toBeInTheDocument();
        expect(screen.queryByText(en.daemon.offline_title)).not.toBeInTheDocument();

        fireEvent.change(search(), { target: { value: "nothing-matches" } });
        expect(await screen.findByText(en.search.no_results)).toBeInTheDocument();
        expect(screen.queryByText(en.clipboard.empty_title)).not.toBeInTheDocument();
    });
});

describe("App – overlay lifecycle", () => {
    it("resets to a fresh clipboard view on overlay-shown", async () => {
        await renderLoaded();
        press("3", { ctrlKey: true });
        await waitFor(() => expect(activeTab()).toHaveAccessibleName(en.tabs.symbols));
        fireEvent.change(search(), { target: { value: "arrow" } });

        const fetchesBefore = calls("get_items").length;
        await act(async () => { events["overlay-shown"]?.({}); });

        await waitFor(() => expect(activeTab()).toHaveAccessibleName(en.tabs.clipboard));
        expect(search()).toHaveValue("");
        await waitFor(() => expect(selectedRow()).toBe(rows()[0]));
        await waitFor(() => expect(document.activeElement).toBe(search()));
        expect(calls("get_items").length).toBeGreaterThan(fetchesBefore);
    });

    it("pins the overlay while settings are open and unpins on close", async () => {
        await renderLoaded();
        fireEvent.click(screen.getByRole("button", { name: en.settings.title }));
        await waitFor(() => expect(calls("set_overlay_pinned")).toEqual([{ pinned: true }]));
        expect(screen.getByRole("dialog")).toBeInTheDocument();

        // The global handler stands down while the panel is open.
        press("Enter");
        expect(calls("paste_item")).toHaveLength(0);

        press("Escape");
        await waitFor(() => expect(calls("set_overlay_pinned")).toEqual([{ pinned: true }, { pinned: false }]));
        expect(screen.queryByRole("dialog")).not.toBeInTheDocument();
    });

    it("keeps the window draggable while the full-window settings panel is open", async () => {
        await renderLoaded();
        fireEvent.click(screen.getByRole("button", { name: en.settings.title }));
        const dialog = await screen.findByRole("dialog");
        const title = within(dialog).getByRole("heading", { name: en.settings.title });
        expect(title).toHaveAttribute("data-tauri-drag-region");
        expect(title.closest(".modal-header")).toHaveAttribute("data-tauri-drag-region");

        // Pressing the header tells the backend a move starts (Wayland focus).
        fireEvent.mouseDown(title, { button: 0 });
        expect(calls("overlay_drag_started")).toHaveLength(1);
        // Controls inside the header do not start a move.
        fireEvent.mouseDown(within(dialog).getByRole("button", { name: en.update.close }), { button: 0 });
        expect(calls("overlay_drag_started")).toHaveLength(1);
    });

    it("uses ConfirmDialog (not window.confirm) before clearing history", async () => {
        await renderLoaded();
        fireEvent.click(screen.getByRole("button", { name: en.header.clear_all }));
        expect(screen.getByRole("alertdialog")).toHaveTextContent(en.confirm.clear_all);
        expect(calls("clear_all")).toHaveLength(0);
        fireEvent.click(within(screen.getByRole("alertdialog")).getByRole("button", { name: en.confirm.confirm }));
        await waitFor(() => expect(calls("clear_all")).toHaveLength(1));
    });
});

describe("App – settings are one source of truth", () => {
    it("applies a theme change live and saves the whole config, unknown fields included", async () => {
        await renderLoaded();
        await waitFor(() => expect(document.documentElement).toHaveAttribute("data-theme", "dark"));
        fireEvent.click(screen.getByRole("button", { name: en.settings.title }));
        fireEvent.click(screen.getByRole("tab", { name: en.settings.tab_appearance }));
        fireEvent.click(screen.getByRole("radio", { name: "Nord" }));

        expect(document.documentElement).toHaveAttribute("data-theme", "nord");
        await waitFor(() => expect(calls("save_config")).toHaveLength(1));
        const saved = calls("save_config")[0].config;
        expect(saved.ui.theme).toBe("nord");
        expect(saved.ui.window_width).toBe(420);
        expect(saved.future_field).toEqual({ keep: true });
        expect(saved.storage).toEqual(CONFIG.storage);
    });

    it("applies the configured surface style as html[data-morph], defaulting to none", async () => {
        // CONFIG predates the setting, like an old config file.
        await renderLoaded();
        await waitFor(() => expect(document.documentElement).toHaveAttribute("data-morph", "none"));
    });

    it("applies a stored surface style on start", async () => {
        installBackend({ config: { ...CONFIG, ui: { ...CONFIG.ui, morphism: "clay" } } });
        await renderLoaded();
        await waitFor(() => expect(document.documentElement).toHaveAttribute("data-morph", "clay"));
        expect(document.documentElement).toHaveAttribute("data-theme", "dark");
    });

    it("switches the surface style from the Style section, by click and by arrow keys", async () => {
        await renderLoaded();
        fireEvent.click(screen.getByRole("button", { name: en.settings.title }));
        fireEvent.click(screen.getByRole("tab", { name: en.settings.tab_appearance }));

        const group = screen.getByRole("radiogroup", { name: en.settings.morph.title });
        const radios = within(group).getAllByRole("radio");
        expect(radios.length).toBeGreaterThanOrEqual(23);
        // Each card carries a live preview styled by the same data-morph rules.
        expect(group.querySelectorAll(".morph-swatch[data-morph]")).toHaveLength(radios.length);
        const classic = within(group).getByRole("radio", { name: en.settings.morph.none });
        expect(classic).toHaveAttribute("aria-checked", "true");
        expect(classic).toHaveAttribute("tabindex", "0");
        expect(radios.filter((r) => r.tabIndex === 0)).toHaveLength(1);

        fireEvent.click(within(group).getByRole("radio", { name: en.settings.morph.glass }));
        expect(document.documentElement).toHaveAttribute("data-morph", "glass");
        expect(document.documentElement).toHaveAttribute("data-theme", "dark");
        const glass = within(group).getByRole("radio", { name: en.settings.morph.glass });
        expect(glass).toHaveAttribute("aria-checked", "true");
        expect(classic).toHaveAttribute("aria-checked", "false");

        glass.focus();
        fireEvent.keyDown(glass, { key: "ArrowRight" });
        const frosted = within(group).getByRole("radio", { name: en.settings.morph.frosted });
        expect(frosted).toHaveAttribute("aria-checked", "true");
        expect(document.activeElement).toBe(frosted);
        expect(document.documentElement).toHaveAttribute("data-morph", "frosted");

        await waitFor(() => expect(calls("save_config").length).toBeGreaterThan(0));
        const saved = calls("save_config").pop().config;
        expect(saved.ui.morphism).toBe("frosted");
        expect(saved.ui.theme).toBe("dark");
        expect(saved.future_field).toEqual({ keep: true });
    });

    it("keeps the root font size on whole pixels at any zoom (no subpixel blur)", async () => {
        installBackend({ config: { ...CONFIG, ui: { ...CONFIG.ui, zoom: 120 } } });
        await renderLoaded();
        await waitFor(() => expect(document.documentElement.style.fontSize).toBe("19px"));
    });

    it("exposes the hide_on_blur and auto_paste toggles", async () => {
        await renderLoaded();
        fireEvent.click(screen.getByRole("button", { name: en.settings.title }));
        const autoPaste = await screen.findByRole("switch", { name: en.settings.auto_paste });
        const hideOnBlur = screen.getByRole("switch", { name: en.settings.hide_on_blur });
        expect(autoPaste).toBeChecked();
        expect(hideOnBlur).toBeChecked();
        fireEvent.click(autoPaste);
        fireEvent.click(hideOnBlur);
        await waitFor(() => expect(calls("save_config").length).toBeGreaterThan(0));
        const saved = calls("save_config").pop().config;
        expect(saved.ui.auto_paste).toBe(false);
        expect(saved.ui.hide_on_blur).toBe(false);
    });
});

describe("App – image thumbnails", () => {
    it("requests a downsized thumbnail once per image, not on every refresh", async () => {
        installBackend({ items: [item("img1", "image", "640x400", { content: "/blobs/a.png" }), ...ITEMS] });
        renderApp();
        await waitFor(() => expect(rows()).toHaveLength(ITEMS.length + 1));
        await waitFor(() => expect(calls("get_image_base64")).toEqual([{ path: "/blobs/a.png", maxSize: 256 }]));

        const fetchesBefore = calls("get_items").length;
        await act(async () => { events["clipboard-updated"]?.({ payload: 6 }); });
        await waitFor(() => expect(calls("get_items").length).toBeGreaterThan(fetchesBefore));
        expect(calls("get_image_base64")).toHaveLength(1);
    });
});

describe("App – passive overlay and the shortcut method", () => {
    it("shows the passive hint only while shown without focus, and replays forwarded keys", async () => {
        await renderLoaded();
        await act(async () => { events["overlay-shown"]?.({ payload: { passive: true } }); });
        expect(await screen.findByText(en.overlay.passive_hint)).toBeInTheDocument();

        // The backend forwards the navigation keys its hook swallowed.
        await waitFor(() => expect(selectedRow()).toBe(rows()[0]));
        await act(async () => { events["overlay-remote-input"]?.({ payload: { kind: "key", key: "ArrowDown" } }); });
        await waitFor(() => expect(selectedRow()).toBe(rows()[1]));
        await act(async () => { events["overlay-remote-input"]?.({ payload: { kind: "key", key: "Enter" } }); });
        await waitFor(() => expect(calls("paste_item")).toEqual([{ id: ITEMS[1].id }]));

        await act(async () => { events["overlay-shown"]?.({ payload: { passive: false } }); });
        await waitFor(() => expect(screen.queryByText(en.overlay.passive_hint)).not.toBeInTheDocument());
    });

    it("lets Linux users pick the portal and follows the late shortcut-status answer", async () => {
        await renderLoaded();
        fireEvent.click(screen.getByRole("button", { name: en.settings.title }));
        fireEvent.click(screen.getByRole("tab", { name: en.settings.tab_keyboard }));
        const select = await screen.findByLabelText(en.shortcut.backend);
        expect(select).toHaveValue("auto");

        fireEvent.change(select, { target: { value: "portal" } });
        await waitFor(() => expect(calls("save_config").length).toBeGreaterThan(0));
        expect(calls("save_config").pop().config.ui.shortcut_backend).toBe("portal");

        await act(async () => {
            events["shortcut-status"]?.({
                payload: { shortcut: "Ctrl+/", registered: true, method: "portal", message: null },
            });
        });
        expect(
            await screen.findByText(`${en.shortcut.method}: ${en.shortcut.method_portal}`)
        ).toBeInTheDocument();
    });
});
