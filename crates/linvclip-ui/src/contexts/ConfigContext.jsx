import { createContext, useCallback, useContext, useEffect, useLayoutEffect, useMemo, useRef, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { useTranslation } from "../i18n/index.jsx";

/**
 * Single source of truth for user settings.
 *
 * The backend config (`get_config` / `save_config`) is authoritative. Theme,
 * accent, zoom and window size are read from it, applied to the DOM here and
 * nowhere else, and mirrored to localStorage only so the next start can paint
 * with the right theme before the config arrives.
 *
 * `updateConfig` always works on the whole object that came from the backend
 * and sends the whole object back, so fields this UI does not know about are
 * preserved.
 */

const CACHE_KEY = "linvclip_ui_cache";
const PREFS_KEY = "linvclip_ui_prefs";
const SAVE_DEBOUNCE_MS = 250;

export const ZOOM_MIN = 50;
export const ZOOM_MAX = 200;
export const ZOOM_STEP = 10;
export const ZOOM_DEFAULT = 100;

export const WINDOW_LIMITS = { minW: 320, maxW: 1800, minH: 400, maxH: 900 };
export const PREVIEW_WIDTH_LIMITS = { min: 250, max: 600 };

const DEFAULT_UI = {
    theme: "dark",
    accent_color: "auto",
    morphism: "none",
    shortcut_backend: "auto",
    zoom: ZOOM_DEFAULT,
    language: "en",
    window_width: 420,
    window_height: 520,
    window_position: "mouse",
    tray_items: 5,
    hide_on_blur: true,
    auto_paste: true,
};

const CACHED_FIELDS = ["theme", "accent_color", "morphism", "zoom", "language", "window_width", "window_height"];

const DEFAULT_PREFS = { showPreview: false, previewWidth: 380 };

function readJson(key) {
    try {
        const value = JSON.parse(localStorage.getItem(key) || "null");
        return value && typeof value === "object" ? value : null;
    } catch {
        return null;
    }
}

function readCache() {
    const cached = readJson(CACHE_KEY);
    if (cached) return cached;
    // Keys written by releases before the cache was consolidated.
    const legacy = {};
    const theme = localStorage.getItem("theme");
    const accent = localStorage.getItem("accent_color");
    const zoom = parseInt(localStorage.getItem("linvclip_zoom"), 10);
    if (theme) legacy.theme = theme;
    if (accent) legacy.accent_color = accent;
    if (zoom) legacy.zoom = zoom;
    return legacy;
}

function readPrefs() {
    const stored = readJson(PREFS_KEY);
    if (stored) return { ...DEFAULT_PREFS, ...stored };
    const width = parseInt(localStorage.getItem("previewWidth"), 10);
    return {
        showPreview: localStorage.getItem("showPreview") === "true",
        previewWidth: width || DEFAULT_PREFS.previewWidth,
    };
}

export function clampZoom(value) {
    const n = parseInt(value, 10);
    return Math.max(ZOOM_MIN, Math.min(ZOOM_MAX, Number.isFinite(n) ? n : ZOOM_DEFAULT));
}

/** "auto" follows the OS colour scheme. */
export function resolveTheme(theme) {
    if (theme !== "auto") return theme || "dark";
    return window.matchMedia?.("(prefers-color-scheme: light)")?.matches
        ? "catppuccin-latte"
        : "catppuccin-mocha";
}

/** Black or white, whichever reads better on `hex`. */
function contrastOn(hex) {
    const m = /^#?([0-9a-f]{6})$/i.exec(hex || "");
    if (!m) return "#ffffff";
    const n = parseInt(m[1], 16);
    const lin = (c) => {
        const v = c / 255;
        return v <= 0.03928 ? v / 12.92 : ((v + 0.055) / 1.055) ** 2.4;
    };
    const lum = 0.2126 * lin(n >> 16) + 0.7152 * lin((n >> 8) & 255) + 0.0722 * lin(n & 255);
    return lum > 0.4 ? "#0b0b14" : "#ffffff";
}

const ACCENT_VARS = ["--accent", "--accent-hover", "--accent-active", "--accent-glow", "--border-focus", "--bg-selected", "--on-accent"];

/** Surface style for `html[data-morph]`; anything unexpected falls back to "none". */
export function resolveMorphism(morphism) {
    return typeof morphism === "string" && /^[a-z0-9-]{1,32}$/.test(morphism) ? morphism : "none";
}

/** The one place that writes theme, surface style, accent and zoom to the document. */
function applyAppearance({ theme, morphism, accent_color: accent, zoom }) {
    const root = document.documentElement;
    root.setAttribute("data-theme", resolveTheme(theme));
    root.setAttribute("data-morph", resolveMorphism(morphism));

    if (accent && accent !== "auto" && /^#[0-9a-f]{6}$/i.test(accent)) {
        root.style.setProperty("--accent", accent);
        root.style.setProperty("--accent-hover", accent + "cc");
        root.style.setProperty("--accent-active", accent);
        root.style.setProperty("--accent-glow", accent + "4d");
        root.style.setProperty("--border-focus", accent + "b3");
        root.style.setProperty("--bg-selected", accent + "38");
        root.style.setProperty("--on-accent", contrastOn(accent));
    } else {
        ACCENT_VARS.forEach((v) => root.style.removeProperty(v));
    }

    const factor = clampZoom(zoom) / 100;
    // Whole pixels: a fractional root size (17.6px at 110 %) puts every
    // rem-based edge and glyph on a subpixel offset, which renders blurry.
    root.style.fontSize = `${Math.round(factor * 16)}px`;
    root.style.setProperty("--zoom-factor", String(factor));
}

const ConfigContext = createContext(null);

export function ConfigProvider({ children }) {
    const { lang, setLang, availableLanguages } = useTranslation();
    const [config, setConfig] = useState(null);
    const [status, setStatus] = useState("loading"); // "loading" | "ready" | "error"
    const [cache] = useState(readCache);
    const [prefs, setPrefsState] = useState(readPrefs);

    const configRef = useRef(null);
    const loadedRef = useRef(false);
    const saveTimer = useRef(null);
    const dirtyRef = useRef(false);

    const ui = useMemo(() => ({ ...DEFAULT_UI, ...cache, ...(config?.ui ?? {}) }), [cache, config]);
    const uiRef = useRef(ui);
    useEffect(() => { uiRef.current = ui; }, [ui]);

    const reload = useCallback(async () => {
        try {
            const cfg = await invoke("get_config");
            if (!cfg || typeof cfg !== "object") throw new Error("empty config");
            // Don't clobber edits made while the request was in flight.
            if (dirtyRef.current && loadedRef.current) return true;
            loadedRef.current = true;
            configRef.current = cfg;
            setConfig(cfg);
            setStatus("ready");
            return true;
        } catch {
            if (!loadedRef.current) setStatus("error");
            return false;
        }
    }, []);

    useEffect(() => { reload(); }, [reload]);

    // Adopt the configured language once the config is known.
    const configLang = config?.ui?.language;
    useEffect(() => {
        if (configLang && configLang !== lang && availableLanguages.includes(configLang)) {
            setLang(configLang);
        }
        // Only when the stored value changes, not when the user switches language.
        // eslint-disable-next-line react-hooks/exhaustive-deps
    }, [configLang]);

    // Theme / style / accent / zoom → DOM, and the fast-start cache. A layout effect,
    // so the very first paint already has the (cached) theme.
    useLayoutEffect(() => {
        applyAppearance(ui);
        const snapshot = {};
        CACHED_FIELDS.forEach((f) => { snapshot[f] = ui[f]; });
        try { localStorage.setItem(CACHE_KEY, JSON.stringify(snapshot)); } catch {}
    }, [ui]);

    // Follow the OS colour scheme while the theme is "auto".
    useEffect(() => {
        const mq = window.matchMedia?.("(prefers-color-scheme: light)");
        if (!mq?.addEventListener) return undefined;
        const handler = () => applyAppearance(uiRef.current);
        mq.addEventListener("change", handler);
        return () => mq.removeEventListener("change", handler);
    }, []);

    const flush = useCallback(async () => {
        if (saveTimer.current) {
            clearTimeout(saveTimer.current);
            saveTimer.current = null;
        }
        if (!dirtyRef.current || !loadedRef.current || !configRef.current) return;
        dirtyRef.current = false;
        try {
            await invoke("save_config", { config: configRef.current });
        } catch (err) {
            dirtyRef.current = true;
            console.error("Saving settings failed:", err);
        }
    }, []);

    const updateConfig = useCallback((updater) => {
        // Before the real config has loaded, edits still apply live (and reach
        // the cache) but are never written back as a partial config.
        const base = configRef.current ?? { ui: uiRef.current };
        const next = updater(base);
        if (next === base) return;
        configRef.current = next;
        setConfig(next);
        if (!loadedRef.current) return;
        dirtyRef.current = true;
        if (saveTimer.current) clearTimeout(saveTimer.current);
        saveTimer.current = setTimeout(flush, SAVE_DEBOUNCE_MS);
    }, [flush]);

    const updateUi = useCallback((patch) => {
        updateConfig((prev) => ({ ...prev, ui: { ...prev.ui, ...patch } }));
    }, [updateConfig]);

    useEffect(() => {
        window.addEventListener("pagehide", flush);
        return () => {
            window.removeEventListener("pagehide", flush);
            flush();
        };
    }, [flush]);

    const setPrefs = useCallback((patch) => {
        setPrefsState((prev) => {
            const next = { ...prev, ...(typeof patch === "function" ? patch(prev) : patch) };
            try { localStorage.setItem(PREFS_KEY, JSON.stringify(next)); } catch {}
            return next;
        });
    }, []);

    const value = useMemo(
        () => ({ config, ui, status, reload, updateConfig, updateUi, flush, prefs, setPrefs }),
        [config, ui, status, reload, updateConfig, updateUi, flush, prefs, setPrefs]
    );

    return <ConfigContext.Provider value={value}>{children}</ConfigContext.Provider>;
}

export function useConfig() {
    const ctx = useContext(ConfigContext);
    if (!ctx) throw new Error("useConfig must be used within <ConfigProvider>");
    return ctx;
}
