import { useState, useEffect, useCallback, useId, useRef } from "react";
import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { useTranslation } from "../i18n/index.jsx";
import { useKeybindings, KEYBINDING_ACTIONS, eventToCombo } from "../contexts/KeybindingContext.jsx";
import { useConfig, clampZoom, ZOOM_MIN, ZOOM_MAX, ZOOM_STEP, WINDOW_LIMITS, PREVIEW_WIDTH_LIMITS } from "../contexts/ConfigContext.jsx";
import { shortcutFromEvent, shortcutParts } from "../utils/shortcut.js";
import Modal from "./Modal.jsx";
import Icon from "./Icon.jsx";
import UpdateModal from "./UpdateModal.jsx";

const WINDOW_PRESETS = [
    { id: "compact", w: 380, h: 480 },
    { id: "default", w: 420, h: 520 },
    { id: "medium",  w: 480, h: 580 },
    { id: "large",   w: 540, h: 640 },
    { id: "wide",    w: 600, h: 700 },
];

const SETTINGS_TABS = [
    { id: "general",    icon: "globe",    key: "settings.tab_general" },
    { id: "appearance", icon: "palette",  key: "settings.tab_appearance" },
    { id: "window",     icon: "monitor",  key: "settings.tab_window" },
    { id: "keyboard",   icon: "keyboard", key: "settings.tab_keyboard" },
    { id: "features",   icon: "sparkles", key: "settings.tab_features" },
    { id: "advanced",   icon: "sliders",  key: "settings.tab_advanced" },
];

const THEME_GROUPS = [
    {
        labelKey: "settings.theme_system",
        themes: [
            { value: "auto",  labelKey: "settings.theme_auto",  colors: ["#1e1e2e", "#eff1f5", "#89b4fa", "#1e66f5"] },
            { value: "dark",  labelKey: "settings.theme_dark",  colors: ["#0f0f19", "#232337", "#818cf8", "#f1f5f9"] },
            { value: "light", labelKey: "settings.theme_light", colors: ["#f8fafc", "#e2e8f0", "#6366f1", "#1e293b"] },
        ],
    },
    {
        labelKey: "settings.theme_catppuccin",
        themes: [
            { value: "catppuccin-latte",     label: "Latte",     colors: ["#eff1f5", "#dce0e8", "#1e66f5", "#4c4f69"] },
            { value: "catppuccin-frappe",    label: "Frappé",    colors: ["#303446", "#3b3f4d", "#8caaee", "#c6d0f5"] },
            { value: "catppuccin-macchiato", label: "Macchiato", colors: ["#24273a", "#2c2f43", "#8aadf4", "#cad3f5"] },
            { value: "catppuccin-mocha",     label: "Mocha",     colors: ["#1e1e2e", "#27273a", "#89b4fa", "#cdd6f4"] },
        ],
    },
    {
        labelKey: "settings.theme_classic",
        themes: [
            { value: "nord",    label: "Nord",    colors: ["#2e3440", "#3b4252", "#88c0d0", "#eceff4"] },
            { value: "dracula", label: "Dracula", colors: ["#282a36", "#44475a", "#bd93f9", "#f8f8f2"] },
        ],
    },
];

/* Surface styles ("morphism"), applied as html[data-morph] next to the colour
   theme. The look of each one lives in styles/morphism.css. */
export const MORPH_GROUPS = [
    { labelKey: "settings.morph.group_glass", styles: ["glass", "frosted", "liquid-glass", "lens", "acrylic", "mica", "aurora"] },
    { labelKey: "settings.morph.group_soft",  styles: ["clay", "neu", "neu-inset", "skeuo", "metallic", "paper"] },
    { labelKey: "settings.morph.group_clean", styles: ["none", "flat", "outline", "bento", "minimal-mono"] },
    { labelKey: "settings.morph.group_bold",  styles: ["neo-brutal", "skew", "gradient-mesh", "holographic"] },
    { labelKey: "settings.morph.group_retro", styles: ["retro-pixel", "cyber", "y2k-aqua"] },
];

const morphLabelKey = (id) => `settings.morph.${id.replace(/-/g, "_")}`;

const ACCENT_PRESETS = [
    { color: "#818cf8", name: "Indigo" },
    { color: "#8b5cf6", name: "Purple" },
    { color: "#34d399", name: "Green" },
    { color: "#f472b6", name: "Pink" },
    { color: "#fb923c", name: "Orange" },
    { color: "#2dd4bf", name: "Teal" },
    { color: "#f87171", name: "Red" },
    { color: "#fbbf24", name: "Amber" },
    { color: "#60a5fa", name: "Blue" },
];

const LANGUAGE_NAMES = { en: "English", pt: "Português", ja: "日本語", hi: "हिन्दी" };

const clamp = (n, min, max) => Math.max(min, Math.min(max, n));

/* ── small form building blocks ───────────────────────────────────────── */

function Section({ title, children }) {
    return (
        <section className="settings-section">
            <h3 className="section-label">{title}</h3>
            {children}
        </section>
    );
}

/** A miniature window (bar, search field, a selected and a plain row) that the
    data-morph rules in morphism.css style exactly like the real app. */
function MorphMini({ id }) {
    return (
        <span className="morph-swatch" data-morph={id} aria-hidden="true">
            <span className="morph-mini">
                <span className="morph-mini-bar"><span className="morph-mini-dot" /><span className="morph-mini-line" /></span>
                <span className="morph-mini-input" />
                <span className="morph-mini-item is-sel"><span className="morph-mini-icon" /><span className="morph-mini-line" /></span>
                <span className="morph-mini-item"><span className="morph-mini-icon" /><span className="morph-mini-line morph-mini-line-short" /></span>
            </span>
        </span>
    );
}

/** One radiogroup over every style: arrow keys move and select, Tab enters
    and leaves at the checked card (roving tabindex). */
function MorphPicker({ value, onChange }) {
    const { t } = useTranslation();
    const titleId = useId();
    const refs = useRef(new Map());
    const all = MORPH_GROUPS.flatMap((g) => g.styles);
    const current = all.includes(value) ? value : "none";

    const onKeyDown = (e) => {
        const i = all.indexOf(current);
        let next = null;
        if (e.key === "ArrowRight" || e.key === "ArrowDown") next = all[(i + 1) % all.length];
        else if (e.key === "ArrowLeft" || e.key === "ArrowUp") next = all[(i - 1 + all.length) % all.length];
        else if (e.key === "Home") next = all[0];
        else if (e.key === "End") next = all[all.length - 1];
        if (!next) return;
        e.preventDefault();
        e.stopPropagation();
        onChange(next);
        refs.current.get(next)?.focus();
    };

    return (
        <section className="settings-section">
            <h3 className="section-label" id={titleId}>{t("settings.morph.title")}</h3>
            <p className="setting-hint">{t("settings.morph.hint")}</p>
            <div className="morph-groups" role="radiogroup" aria-labelledby={titleId} onKeyDown={onKeyDown}>
                {MORPH_GROUPS.map((group) => (
                    <div key={group.labelKey} className="theme-group" role="group" aria-labelledby={`${titleId}-${group.labelKey}`}>
                        <div className="theme-group-label" id={`${titleId}-${group.labelKey}`}>{t(group.labelKey)}</div>
                        <div className="theme-grid morph-grid">
                            {group.styles.map((id) => {
                                const active = current === id;
                                const label = t(morphLabelKey(id));
                                return (
                                    <button
                                        key={id}
                                        ref={(el) => { if (el) refs.current.set(id, el); else refs.current.delete(id); }}
                                        type="button"
                                        role="radio"
                                        aria-checked={active}
                                        tabIndex={active ? 0 : -1}
                                        title={label}
                                        data-morph-option={id}
                                        className={`theme-card morph-card${active ? " theme-card-active" : ""}`}
                                        onClick={() => onChange(id)}
                                    >
                                        <MorphMini id={id} />
                                        <span className="theme-card-name">{label}</span>
                                    </button>
                                );
                            })}
                        </div>
                    </div>
                ))}
            </div>
        </section>
    );
}

/** Label (+ optional description) on the left, control on the right. */
function Row({ label, hint, htmlFor, children, stacked = false }) {
    return (
        <div className={`setting-row${stacked ? " setting-row-stacked" : ""}`}>
            <div className="setting-text">
                {htmlFor ? <label htmlFor={htmlFor} className="setting-label">{label}</label> : <span className="setting-label">{label}</span>}
                {hint && <span className="setting-hint">{hint}</span>}
            </div>
            <div className="setting-control">{children}</div>
        </div>
    );
}

function Switch({ checked, onChange, label, hint, disabled }) {
    const id = useId();
    return (
        <div className="setting-row">
            <div className="setting-text">
                <label htmlFor={id} className="setting-label">{label}</label>
                {hint && <span className="setting-hint">{hint}</span>}
            </div>
            <div className="setting-control">
                <input
                    id={id}
                    type="checkbox"
                    role="switch"
                    className="switch"
                    checked={Boolean(checked)}
                    disabled={disabled}
                    onChange={(e) => onChange(e.target.checked)}
                />
            </div>
        </div>
    );
}

/** Number input that commits (clamped) on blur / Enter, so it can be cleared while typing. */
function NumberField({ id, value, min, max, step = 1, onCommit, suffix, ariaLabel }) {
    const [draft, setDraft] = useState(null);
    const commit = () => {
        if (draft === null) return;
        const n = parseInt(draft, 10);
        setDraft(null);
        if (Number.isFinite(n)) onCommit(clamp(n, min, max));
    };
    return (
        <span className="number-field">
            <input
                id={id}
                type="number"
                className="input input-number"
                min={min}
                max={max}
                step={step}
                value={draft ?? value}
                aria-label={ariaLabel}
                onChange={(e) => setDraft(e.target.value)}
                onBlur={commit}
                onKeyDown={(e) => {
                    if (e.key === "Enter") commit();
                }}
            />
            {suffix && <span className="number-suffix">{suffix}</span>}
        </span>
    );
}

function Slider({ value, min, max, step, onChange, format = (v) => v, ariaLabel }) {
    return (
        <span className="slider-row">
            <input
                type="range"
                className="slider"
                min={min}
                max={max}
                step={step}
                value={value}
                onChange={(e) => onChange(parseInt(e.target.value, 10))}
                aria-label={ariaLabel}
            />
            <span className="slider-value">{format(value)}</span>
        </span>
    );
}

function Keys({ shortcut, os }) {
    const parts = shortcutParts(shortcut, os);
    if (parts.length === 0) return <span className="cs-key-none">—</span>;
    return (
        <span className="shortcut-keys">
            {parts.map((part, i) => (
                <span key={i} className="cs-key-part">
                    {i > 0 && <span className="cs-key-sep">+</span>}
                    <kbd>{part}</kbd>
                </span>
            ))}
        </span>
    );
}

/* ── global shortcut ──────────────────────────────────────────────────── */

/** `ui.shortcut_backend` values (Linux): how the shortcut is registered. */
const SHORTCUT_BACKENDS = ["auto", "desktop", "portal"];

/**
 * The OS-level shortcut that opens the overlay: current value and whether it
 * is actually registered, a recorder, and a one-click Win+V / Super+V preset
 * (the OS usually swallows that combination before the recorder can see it).
 */
function GlobalShortcut({ onCapturingChange }) {
    const { t } = useTranslation();
    const { ui, updateUi } = useConfig();
    const [status, setStatus] = useState(null);
    const [platform, setPlatform] = useState(null);
    const [recording, setRecording] = useState(false);
    const [busy, setBusy] = useState(false);
    const [hint, setHint] = useState(null);
    const [error, setError] = useState(null);

    useEffect(() => {
        let cancelled = false;
        let unlisten;
        invoke("get_shortcut_status")
            .then((s) => { if (!cancelled && s) setStatus(s); })
            .catch((err) => { if (!cancelled) setError(String(err)); });
        invoke("get_platform_info")
            .then((p) => { if (!cancelled && p) setPlatform(p); })
            .catch(() => {});
        // The desktop portal answers once the user has confirmed the
        // shortcut in the desktop's own dialog, long after `set_shortcut`.
        Promise.resolve(listen("shortcut-status", (event) => {
            if (event?.payload) setStatus(event.payload);
        }))
            .then((fn) => {
                if (cancelled) fn?.();
                else unlisten = fn;
            })
            .catch(() => {});
        return () => {
            cancelled = true;
            unlisten?.();
        };
    }, []);

    useEffect(() => {
        onCapturingChange?.(recording);
        return () => onCapturingChange?.(false);
    }, [recording, onCapturingChange]);

    const apply = useCallback(async (shortcut) => {
        setBusy(true);
        setError(null);
        setHint(null);
        try {
            const result = await invoke("set_shortcut", { shortcut });
            if (result) {
                setStatus(result);
                // Keep our copy of the config in step, or the next save would
                // write the old shortcut back.
                updateUi({ shortcut: result.shortcut });
            }
        } catch (err) {
            setError(String(err));
        } finally {
            setBusy(false);
        }
    }, [updateUi]);

    useEffect(() => {
        if (!recording) return undefined;
        const handler = (e) => {
            e.preventDefault();
            e.stopPropagation();
            if (e.key === "Escape") {
                setRecording(false);
                setHint(null);
                return;
            }
            const { shortcut, reason } = shortcutFromEvent(e);
            if (shortcut) {
                setRecording(false);
                apply(shortcut);
            } else if (reason === "no_modifier") {
                setHint(t("shortcut.need_modifier"));
            } else if (reason === "unsupported") {
                setHint(t("shortcut.unsupported_key"));
            }
        };
        window.addEventListener("keydown", handler, true);
        return () => window.removeEventListener("keydown", handler, true);
    }, [recording, apply, t]);

    const os = platform?.os;
    const superLabel = os === "windows" ? "Win+V" : "Super+V";
    const defaultShortcut = platform?.default_shortcut;

    return (
        <Section title={t("shortcut.title")}>
            <p className="setting-hint">{t("shortcut.desc")}</p>

            <div className={`shortcut-card${recording ? " shortcut-card-recording" : ""}`}>
                {recording ? (
                    <span className="shortcut-recording" role="status">
                        <span className="record-dot" aria-hidden="true" />
                        {hint || t("shortcut.recording")}
                    </span>
                ) : (
                    <>
                        <Keys shortcut={status?.shortcut} os={os} />
                        {status && (
                            <span className={`status-pill ${status.registered ? "status-pill-ok" : "status-pill-warn"}`}>
                                <Icon name={status.registered ? "check" : "alert"} />
                                {status.registered ? t("shortcut.active") : t("shortcut.inactive")}
                            </span>
                        )}
                    </>
                )}
            </div>

            {status?.registered && status.method && !recording && (
                <p className="setting-hint">
                    {t("shortcut.method")}: {t(`shortcut.method_${status.method}`)}
                </p>
            )}
            {status?.message && !recording && (
                <div className={status.registered ? "inline-note" : "inline-error"} role={status.registered ? "note" : "alert"}>
                    <Icon name={status.registered ? "info" : "alert"} /> <span>{status.message}</span>
                </div>
            )}
            {error && (
                <div className="inline-error" role="alert">
                    <Icon name="alert" /> <span>{error}</span>
                </div>
            )}

            <div className="button-row">
                <button
                    type="button"
                    className={`btn${recording ? "" : " btn-primary"}`}
                    onClick={() => {
                        setHint(null);
                        setRecording((r) => !r);
                    }}
                    disabled={busy}
                >
                    <Icon name={recording ? "x" : "keyboard"} />
                    {recording ? t("shortcut.cancel_recording") : t("shortcut.record")}
                </button>
                <button
                    type="button"
                    className="btn"
                    onClick={() => apply("Super+V")}
                    disabled={busy || recording || status?.shortcut === "Super+V"}
                >
                    {t("shortcut.use_preset").replace("{keys}", superLabel)}
                </button>
                {defaultShortcut && defaultShortcut !== "Super+V" && (
                    <button
                        type="button"
                        className="btn btn-ghost"
                        onClick={() => apply(defaultShortcut)}
                        disabled={busy || recording || status?.shortcut === defaultShortcut}
                    >
                        {t("shortcut.use_default")}
                    </button>
                )}
            </div>

            {os === "linux" && (
                <Row label={t("shortcut.backend")} hint={t("shortcut.backend_desc")} htmlFor="settings-shortcut-backend" stacked>
                    <select
                        id="settings-shortcut-backend"
                        className="input"
                        value={ui.shortcut_backend || "auto"}
                        disabled={busy || recording}
                        onChange={(e) => {
                            setError(null);
                            // Saving the config re-registers the shortcut;
                            // the result arrives as a `shortcut-status` event.
                            updateUi({ shortcut_backend: e.target.value });
                        }}
                    >
                        {SHORTCUT_BACKENDS.map((value) => (
                            <option key={value} value={value}>{t(`shortcut.backend_${value}`)}</option>
                        ))}
                    </select>
                </Row>
            )}
        </Section>
    );
}

/* ── launch at startup (Windows) ──────────────────────────────────────── */

function LaunchAtStartup() {
    const { t } = useTranslation();
    const [os, setOs] = useState(null);
    const [enabled, setEnabled] = useState(false);
    const [error, setError] = useState(null);

    useEffect(() => {
        let cancelled = false;
        invoke("get_platform_info")
            .then((p) => { if (!cancelled) setOs(p?.os ?? null); })
            // Older backends have no get_platform_info: fall back to the UA.
            .catch(() => { if (!cancelled) setOs(navigator.userAgent.includes("Windows") ? "windows" : null); });
        invoke("is_launch_at_startup_enabled")
            .then((v) => { if (!cancelled) setEnabled(Boolean(v)); })
            .catch(() => {});
        return () => { cancelled = true; };
    }, []);

    // Windows: Run key. Linux: XDG autostart entry. Both start the app
    // hidden in the tray.
    if (os !== "windows" && os !== "linux") return null;

    const toggle = async (next) => {
        setEnabled(next);
        setError(null);
        try {
            await invoke("set_launch_at_startup", { enabled: next });
        } catch (err) {
            setEnabled(!next);
            setError(String(err));
        }
    };

    return (
        <>
            <Switch
                label={t("settings.launch_at_startup")}
                hint={t("settings.launch_at_startup_desc")}
                checked={enabled}
                onChange={toggle}
            />
            {error && (
                <div className="inline-error" role="alert">
                    <Icon name="alert" /> <span>{error}</span>
                </div>
            )}
        </>
    );
}

/* ── panel ────────────────────────────────────────────────────────────── */

function SettingsPanel({ onClose }) {
    const { t, lang, setLang, availableLanguages } = useTranslation();
    const { bindings, vimMode, setVimMode, setBinding, resetBindings, findConflict } = useKeybindings();
    const { config, ui, status, updateConfig, updateUi, flush, prefs, setPrefs } = useConfig();

    const [activeTab, setActiveTab] = useState("general");
    const [editingAction, setEditingAction] = useState(null);
    const [keybindConflict, setKeybindConflict] = useState(null);
    const [recordingShortcut, setRecordingShortcut] = useState(false);
    const [customSize, setCustomSize] = useState(
        () => !WINDOW_PRESETS.some((p) => p.w === ui.window_width && p.h === ui.window_height)
    );
    const [appVersion, setAppVersion] = useState("");
    const [updateStatus, setUpdateStatus] = useState(null); // null | "checking" | UpdateInfo | { error }
    const [showUpdateModal, setShowUpdateModal] = useState(false);

    useEffect(() => {
        invoke("get_app_version").then((v) => setAppVersion(v || "")).catch(() => {});
    }, []);

    const handleClose = useCallback(() => {
        // Commit a field that is still being edited before saving.
        document.activeElement?.blur?.();
        flush();
        onClose();
    }, [flush, onClose]);

    const section = (name) => config?.[name] ?? {};
    const patch = (name, values) =>
        updateConfig((prev) => ({ ...prev, [name]: { ...prev[name], ...values } }));

    const handleLanguageChange = (code) => {
        setLang(code);
        updateUi({ language: code });
    };

    const setWindowSize = (w, h) => {
        updateUi({
            window_width: clamp(w, WINDOW_LIMITS.minW, WINDOW_LIMITS.maxW),
            window_height: clamp(h, WINDOW_LIMITS.minH, WINDOW_LIMITS.maxH),
        });
    };

    const currentPreset = WINDOW_PRESETS.find((p) => p.w === ui.window_width && p.h === ui.window_height);

    const handleCheckUpdate = useCallback(async () => {
        setUpdateStatus("checking");
        try {
            const isWindows = navigator.userAgent.includes("Windows");
            const info = await invoke(isWindows ? "check_for_updates_via_plugin" : "check_for_updates");
            setUpdateStatus(info ?? { error: "no response" });
            if (info?.has_update) setShowUpdateModal(true);
        } catch (err) {
            setUpdateStatus({ error: String(err) });
        }
    }, []);

    /* ── Tab content ── */

    const renderGeneralTab = () => (
        <>
            <Section title={t("settings.tab_general")}>
                <Row label={t("settings.language")} htmlFor="settings-language">
                    <select
                        id="settings-language"
                        className="input"
                        value={lang}
                        onChange={(e) => handleLanguageChange(e.target.value)}
                    >
                        {availableLanguages.map((code) => (
                            <option key={code} value={code}>{LANGUAGE_NAMES[code] || code}</option>
                        ))}
                    </select>
                </Row>
                <Row label={t("settings.tray_items")} hint={t("settings.tray_items_desc")} stacked>
                    <Slider
                        min={3}
                        max={15}
                        step={1}
                        value={ui.tray_items}
                        onChange={(v) => updateUi({ tray_items: clamp(v, 3, 15) })}
                        ariaLabel={t("settings.tray_items")}
                    />
                </Row>
            </Section>

            <Section title={t("settings.behavior")}>
                <Switch
                    label={t("settings.auto_paste")}
                    hint={t("settings.auto_paste_desc")}
                    checked={ui.auto_paste}
                    onChange={(v) => updateUi({ auto_paste: v })}
                />
                <Switch
                    label={t("settings.hide_on_blur")}
                    hint={t("settings.hide_on_blur_desc")}
                    checked={ui.hide_on_blur}
                    onChange={(v) => updateUi({ hide_on_blur: v })}
                />
                <LaunchAtStartup />
            </Section>
        </>
    );

    const renderAppearanceTab = () => (
        <>
            <Section title={t("settings.theme")}>
                {THEME_GROUPS.map((group) => (
                    <div key={group.labelKey} className="theme-group">
                        <div className="theme-group-label" id={`theme-group-${group.labelKey}`}>{t(group.labelKey)}</div>
                        <div className="theme-grid" role="radiogroup" aria-labelledby={`theme-group-${group.labelKey}`}>
                            {group.themes.map((th) => {
                                const active = ui.theme === th.value;
                                return (
                                    <button
                                        key={th.value}
                                        type="button"
                                        role="radio"
                                        aria-checked={active}
                                        className={`theme-card${active ? " theme-card-active" : ""}`}
                                        onClick={() => updateUi({ theme: th.value })}
                                    >
                                        <span className="theme-card-swatches">
                                            {th.colors.map((c, i) => <span key={i} style={{ background: c }} />)}
                                        </span>
                                        <span className="theme-card-name">{th.label || t(th.labelKey)}</span>
                                    </button>
                                );
                            })}
                        </div>
                    </div>
                ))}
            </Section>

            <MorphPicker value={ui.morphism} onChange={(id) => updateUi({ morphism: id })} />

            <Section title={t("settings.accent_color")}>
                <div className="accent-presets" role="radiogroup" aria-label={t("settings.accent_color")}>
                    <button
                        type="button"
                        role="radio"
                        aria-checked={ui.accent_color === "auto"}
                        className={`color-dot color-dot-auto${ui.accent_color === "auto" ? " active" : ""}`}
                        onClick={() => updateUi({ accent_color: "auto" })}
                        title={t("settings.accent_auto")}
                        aria-label={t("settings.accent_auto")}
                    />
                    {ACCENT_PRESETS.map((p) => (
                        <button
                            key={p.color}
                            type="button"
                            role="radio"
                            aria-checked={ui.accent_color === p.color}
                            className={`color-dot${ui.accent_color === p.color ? " active" : ""}`}
                            style={{ background: p.color }}
                            onClick={() => updateUi({ accent_color: p.color })}
                            title={p.name}
                            aria-label={p.name}
                        />
                    ))}
                </div>
                <Row label={t("settings.accent_custom")} htmlFor="settings-accent-custom">
                    <input
                        id="settings-accent-custom"
                        type="color"
                        className="color-input"
                        value={ui.accent_color !== "auto" ? ui.accent_color : "#818cf8"}
                        onChange={(e) => updateUi({ accent_color: e.target.value })}
                    />
                </Row>
            </Section>
        </>
    );

    const renderWindowTab = () => (
        <>
            <Section title={t("settings.window_position")}>
                <div className="segmented" role="radiogroup" aria-label={t("settings.window_position")}>
                    {[["fixed", "settings.position_fixed"], ["mouse", "settings.position_mouse"]].map(([mode, key]) => (
                        <button
                            key={mode}
                            type="button"
                            role="radio"
                            aria-checked={ui.window_position === mode}
                            className={`segmented-btn${ui.window_position === mode ? " active" : ""}`}
                            onClick={() => updateUi({ window_position: mode })}
                        >
                            {t(key)}
                        </button>
                    ))}
                </div>
            </Section>

            <Section title={t("settings.size_zoom")}>
                <Slider
                    min={ZOOM_MIN}
                    max={ZOOM_MAX}
                    step={ZOOM_STEP}
                    value={clampZoom(ui.zoom)}
                    onChange={(v) => updateUi({ zoom: clampZoom(v) })}
                    format={(v) => `${v}%`}
                    ariaLabel={t("settings.size_zoom")}
                />
            </Section>

            <Section title={t("settings.window_size")}>
                <Row label={t("settings.window_size")} htmlFor="settings-window-preset">
                    <select
                        id="settings-window-preset"
                        className="input"
                        value={customSize || !currentPreset ? "custom" : currentPreset.id}
                        onChange={(e) => {
                            const preset = WINDOW_PRESETS.find((p) => p.id === e.target.value);
                            setCustomSize(!preset);
                            if (preset) setWindowSize(preset.w, preset.h);
                        }}
                    >
                        {WINDOW_PRESETS.map((p) => (
                            <option key={p.id} value={p.id}>
                                {t("settings.win_preset_" + p.id)} ({p.w}×{p.h})
                            </option>
                        ))}
                        <option value="custom">{t("settings.win_custom")}</option>
                    </select>
                </Row>
                {(customSize || !currentPreset) && (
                    <>
                        <Row label={t("settings.win_width")} htmlFor="settings-window-width">
                            <NumberField
                                id="settings-window-width"
                                min={WINDOW_LIMITS.minW}
                                max={WINDOW_LIMITS.maxW}
                                value={ui.window_width}
                                onCommit={(w) => setWindowSize(w, ui.window_height)}
                                suffix="px"
                            />
                        </Row>
                        <Row label={t("settings.win_height")} htmlFor="settings-window-height">
                            <NumberField
                                id="settings-window-height"
                                min={WINDOW_LIMITS.minH}
                                max={WINDOW_LIMITS.maxH}
                                value={ui.window_height}
                                onCommit={(h) => setWindowSize(ui.window_width, h)}
                                suffix="px"
                            />
                        </Row>
                    </>
                )}
                <Row label={t("settings.preview_panel_width")} stacked>
                    <Slider
                        min={PREVIEW_WIDTH_LIMITS.min}
                        max={PREVIEW_WIDTH_LIMITS.max}
                        step={10}
                        value={prefs.previewWidth}
                        onChange={(v) => setPrefs({ previewWidth: clamp(v, PREVIEW_WIDTH_LIMITS.min, PREVIEW_WIDTH_LIMITS.max) })}
                        format={(v) => `${v}px`}
                        ariaLabel={t("settings.preview_panel_width")}
                    />
                </Row>
            </Section>
        </>
    );

    const renderKeyboardTab = () => (
        <>
            <GlobalShortcut onCapturingChange={setRecordingShortcut} />

            <Section title={t("settings.keyboard_shortcuts")}>
                <Switch
                    label={t("settings.vim_mode")}
                    hint={t("settings.vim_mode_desc")}
                    checked={vimMode}
                    onChange={setVimMode}
                />

                <div className="keybind-editor">
                    {Object.entries(KEYBINDING_ACTIONS).map(([category, actions]) => (
                        <div key={category} className="keybind-category">
                            <div className="theme-group-label">{t("keybind.cat_" + category.toLowerCase())}</div>
                            {actions.map(({ action, label }) => (
                                <div key={action} className="keybind-row">
                                    <span className="keybind-action">{t(label)}</span>
                                    {editingAction === action ? (
                                        <button
                                            type="button"
                                            className="keybind-key keybind-key-editing"
                                            autoFocus
                                            onKeyDown={(e) => {
                                                e.preventDefault();
                                                e.stopPropagation();
                                                if (["Control", "Shift", "Alt", "Meta"].includes(e.key)) return;
                                                if (e.key === "Escape") {
                                                    setEditingAction(null);
                                                    setKeybindConflict(null);
                                                    return;
                                                }
                                                const combo = eventToCombo(e);
                                                const conflict = findConflict(combo, action);
                                                if (conflict) {
                                                    setKeybindConflict({ combo, action: conflict });
                                                } else {
                                                    setBinding(action, combo);
                                                    setEditingAction(null);
                                                    setKeybindConflict(null);
                                                }
                                            }}
                                            onBlur={() => { setEditingAction(null); setKeybindConflict(null); }}
                                        >
                                            {t("settings.press_key")}
                                        </button>
                                    ) : (
                                        <button
                                            type="button"
                                            className="keybind-key"
                                            onClick={() => { setEditingAction(action); setKeybindConflict(null); }}
                                        >
                                            {bindings[action] || "—"}
                                        </button>
                                    )}
                                </div>
                            ))}
                        </div>
                    ))}
                </div>

                {keybindConflict && (
                    <div className="inline-error" role="alert">
                        <Icon name="alert" />
                        <span>
                            {t("settings.conflict_warning")}: {keybindConflict.combo} → {t("keybind." + keybindConflict.action)}
                        </span>
                    </div>
                )}

                <div className="button-row">
                    <button type="button" className="btn" onClick={resetBindings}>
                        <Icon name="refresh" /> {t("settings.reset_defaults")}
                    </button>
                </div>
            </Section>
        </>
    );

    const renderFeaturesTab = () => (
        <>
            <Section title={t("settings.smart_features")}>
                <Switch
                    label={t("settings.smart_paste")}
                    checked={section("features").smart_paste ?? true}
                    onChange={(v) => patch("features", { smart_paste: v })}
                />
                <Switch
                    label={t("settings.auto_ocr")}
                    checked={section("features").auto_ocr ?? false}
                    onChange={(v) => patch("features", { auto_ocr: v })}
                />
            </Section>
            <Section title={t("settings.security")}>
                <Switch
                    label={t("settings.redact_sensitive")}
                    checked={section("features").redact_sensitive ?? true}
                    onChange={(v) => patch("features", { redact_sensitive: v })}
                />
                <Switch
                    label={t("settings.clear_after_paste")}
                    checked={section("security").clear_after_paste ?? false}
                    onChange={(v) => patch("security", { clear_after_paste: v })}
                />
                <Row label={t("settings.sensitive_expiry")} htmlFor="sensitive-expiry">
                    <NumberField
                        id="sensitive-expiry"
                        min={0}
                        max={1440}
                        value={section("security").sensitive_expiry_minutes ?? 0}
                        onCommit={(v) => patch("security", { sensitive_expiry_minutes: v })}
                    />
                </Row>
            </Section>
        </>
    );

    const renderAdvancedTab = () => (
        <>
            <Section title={t("settings.daemon")}>
                <Row label={t("settings.poll_interval")} htmlFor="poll-interval">
                    <NumberField
                        id="poll-interval"
                        min={50}
                        max={5000}
                        step={50}
                        value={section("daemon").poll_interval_ms ?? 250}
                        onCommit={(v) => patch("daemon", { poll_interval_ms: v })}
                    />
                </Row>
                <Row label={t("settings.log_level")} htmlFor="log-level">
                    <select
                        id="log-level"
                        className="input"
                        value={section("daemon").log_level ?? "info"}
                        onChange={(e) => patch("daemon", { log_level: e.target.value })}
                    >
                        {["trace", "debug", "info", "warn", "error"].map((level) => (
                            <option key={level} value={level}>{level[0].toUpperCase() + level.slice(1)}</option>
                        ))}
                    </select>
                </Row>
            </Section>

            <Section title={t("settings.storage")}>
                <Row label={t("settings.max_items")} htmlFor="max-items">
                    <NumberField
                        id="max-items"
                        min={100}
                        max={100000}
                        value={section("storage").max_items ?? 10000}
                        onCommit={(v) => patch("storage", { max_items: v })}
                    />
                </Row>
                <Row label={t("settings.expiry_days")} htmlFor="expiry-days">
                    <NumberField
                        id="expiry-days"
                        min={1}
                        max={365}
                        value={section("storage").expiry_days ?? 30}
                        onCommit={(v) => patch("storage", { expiry_days: v })}
                    />
                </Row>
                <Row label={t("settings.max_size")} htmlFor="max-size">
                    <NumberField
                        id="max-size"
                        min={1}
                        max={200}
                        value={Math.round((section("storage").max_item_size_bytes ?? 52428800) / 1048576)}
                        onCommit={(v) => patch("storage", { max_item_size_bytes: v * 1048576 })}
                    />
                </Row>
            </Section>

            <Section title={t("settings.security")}>
                <Switch
                    label={t("settings.incognito")}
                    checked={section("security").incognito ?? false}
                    onChange={(v) => patch("security", { incognito: v })}
                />
                <Row label={t("settings.blacklisted_apps")} htmlFor="blacklist" stacked>
                    <BlacklistField
                        id="blacklist"
                        value={section("security").blacklisted_apps ?? []}
                        onCommit={(apps) => patch("security", { blacklisted_apps: apps })}
                    />
                </Row>
            </Section>

            <Section title={t("settings.updates")}>
                <Row label={`LinVClipBoard v${appVersion || "…"}`} hint={updateStatusText()}>
                    <button
                        type="button"
                        className="btn"
                        onClick={handleCheckUpdate}
                        disabled={updateStatus === "checking"}
                    >
                        {updateStatus === "checking" ? <span className="spinner spinner-sm" /> : <Icon name="refresh" />}
                        {updateStatus === "checking" ? t("settings.checking") : t("settings.check_updates")}
                    </button>
                </Row>
                {updateStatus?.error && (
                    <div className="inline-error" role="alert">
                        <Icon name="alert" /> <span>{updateStatus.error}</span>
                    </div>
                )}
                {updateStatus?.has_update && (
                    <div className="button-row">
                        <button type="button" className="btn btn-primary" onClick={() => setShowUpdateModal(true)}>
                            <Icon name="download" /> {t("settings.download")}
                        </button>
                    </div>
                )}
            </Section>
        </>
    );

    const updateStatusText = () => {
        if (!updateStatus || updateStatus === "checking" || updateStatus.error) return null;
        return updateStatus.has_update
            ? t("settings.update_available").replace("{v}", updateStatus.latest_version)
            : t("settings.up_to_date");
    };

    const TAB_RENDERERS = {
        general: renderGeneralTab,
        appearance: renderAppearanceTab,
        window: renderWindowTab,
        keyboard: renderKeyboardTab,
        features: renderFeaturesTab,
        advanced: renderAdvancedTab,
    };

    return (
        <Modal
            className="settings-panel"
            overlayClassName="modal-overlay-fill"
            labelledBy="settings-title"
            onClose={handleClose}
            // Escape belongs to the recorder / keybinding editor while they capture keys.
            closeOnEscape={!recordingShortcut && !editingAction}
        >
            <div className="modal-header" data-tauri-drag-region>
                <Icon name="settings" />
                <h2 id="settings-title" className="modal-title" data-tauri-drag-region>{t("settings.title")}</h2>
                <button type="button" className="icon-btn" onClick={handleClose} aria-label={t("update.close")} title={t("update.close")}>
                    <Icon name="x" />
                </button>
            </div>

            <div className="settings-tab-bar" role="tablist" aria-label={t("settings.title")}>
                {SETTINGS_TABS.map((tab) => (
                    <button
                        key={tab.id}
                        type="button"
                        role="tab"
                        id={`settings-tab-${tab.id}`}
                        aria-selected={activeTab === tab.id}
                        aria-controls="settings-body"
                        className={`settings-tab${activeTab === tab.id ? " active" : ""}`}
                        onClick={() => setActiveTab(tab.id)}
                        title={t(tab.key)}
                        data-autofocus={tab.id === "general" ? "" : undefined}
                    >
                        <Icon name={tab.icon} />
                        <span className="settings-tab-label">{t(tab.key)}</span>
                    </button>
                ))}
            </div>

            <div
                id="settings-body"
                className="settings-body scroll-area"
                role="tabpanel"
                aria-labelledby={`settings-tab-${activeTab}`}
            >
                {status === "error" && (
                    <div className="inline-error" role="alert">
                        <Icon name="alert" /> <span>{t("settings.load_failed")}</span>
                    </div>
                )}
                {TAB_RENDERERS[activeTab]?.()}
            </div>

            <div className="settings-footer">
                <span className="settings-footer-hint">
                    <Icon name="check" /> {t("settings.autosave_hint")}
                </span>
                <span className="settings-footer-brand">{t("app.footer")}</span>
            </div>

            {showUpdateModal && updateStatus?.has_update && (
                <UpdateModal updateInfo={updateStatus} onClose={() => setShowUpdateModal(false)} />
            )}
        </Modal>
    );
}

/** Comma-separated list, committed on blur so typing ", " isn't eaten mid-edit. */
function BlacklistField({ id, value, onCommit }) {
    const [draft, setDraft] = useState(null);
    return (
        <input
            id={id}
            type="text"
            className="input"
            value={draft ?? value.join(", ")}
            onChange={(e) => setDraft(e.target.value)}
            onBlur={() => {
                if (draft === null) return;
                onCommit(draft.split(",").map((s) => s.trim()).filter(Boolean));
                setDraft(null);
            }}
        />
    );
}

export default SettingsPanel;
