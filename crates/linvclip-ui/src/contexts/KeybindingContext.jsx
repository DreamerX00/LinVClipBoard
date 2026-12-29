import { createContext, useContext, useState, useEffect, useCallback, useRef } from "react";

/**
 * Default keybinding map: action → key combo string.
 * Key combos follow the format: "Ctrl+Shift+k", "ArrowDown", "Enter", etc.
 */
const DEFAULT_BINDINGS = {
    // Navigation
    select_next: "ArrowDown",
    select_prev: "ArrowUp",
    select_first: "Home",
    select_last: "End",
    page_down: "PageDown",
    page_up: "PageUp",
    // Actions
    paste_selected: "Enter",
    delete_selected: "Delete",
    pin_selected: "p",
    copy_selected: "c",
    search_focus: "/",
    close_window: "Escape",
    toggle_preview: "ArrowRight",
    close_preview: "ArrowLeft",
    context_menu: "Shift+F10",
    select_all: "Ctrl+a",
    clear_search: "Ctrl+l",
    // Tabs
    tab_clipboard: "1",
    tab_emojis: "2",
    tab_symbols: "3",
    tab_gifs: "4",
    tab_snippets: "5",
    tab_colors: "6",
    // Cheat sheet
    // Not Ctrl+/: that is the default *global* shortcut on Linux, so the
    // desktop would close the overlay before this binding ever saw the key.
    show_cheatsheet: "F1",
};

/** Vim-mode additional/override bindings (active only when vimMode is on). */
const VIM_BINDINGS = {
    select_next: "j",
    select_prev: "k",
    select_first: "gg",
    select_last: "G",
    paste_selected: "y",
    delete_selected: "dd",
    pin_selected: "p",
    search_focus: "/",
    toggle_preview: "o",
    show_cheatsheet: "?",
    page_down: "Ctrl+d",
    page_up: "Ctrl+u",
    vim_toggle_select: "v",
};

const KEYBINDING_STORAGE_KEY = "linvclip_keybindings";
const VIM_MODE_STORAGE_KEY = "linvclip_vim_mode";

const KeybindingContext = createContext(null);

/**
 * Defaults that earlier versions wrote to storage for every user (they
 * persisted the whole map, not just the changes). A stored value equal to
 * one of these was never a choice, so it follows the current default.
 */
const RETIRED_DEFAULTS = {
    show_cheatsheet: "Ctrl+/",
};

/** The entries of `bindings` that differ from the defaults. */
export function customBindings(bindings) {
    const custom = {};
    for (const [action, combo] of Object.entries(bindings)) {
        if (combo !== DEFAULT_BINDINGS[action]) custom[action] = combo;
    }
    return custom;
}

/** Defaults overlaid with the user's stored customisations. */
export function loadBindings() {
    try {
        const stored = JSON.parse(localStorage.getItem(KEYBINDING_STORAGE_KEY) || "{}");
        for (const [action, retired] of Object.entries(RETIRED_DEFAULTS)) {
            if (stored[action] === retired) delete stored[action];
        }
        return { ...DEFAULT_BINDINGS, ...stored };
    } catch {
        return { ...DEFAULT_BINDINGS };
    }
}

/**
 * Parse a key event into a combo string like "Ctrl+Shift+k".
 */
export function eventToCombo(e) {
    const parts = [];
    if (e.ctrlKey || e.metaKey) parts.push("Ctrl");
    if (e.altKey) parts.push("Alt");
    if (e.shiftKey && e.key.length > 1) parts.push("Shift"); // don't add Shift for printable chars
    // Normalize key
    let key = e.key;
    if (key === " ") key = "Space";
    parts.push(key);
    return parts.join("+");
}

const TAB_ACTIONS = ["tab_clipboard", "tab_emojis", "tab_symbols", "tab_gifs", "tab_snippets", "tab_colors"];

/** Keys that edit or move within the text of a non-empty search box. */
const TEXT_FIELD_KEYS = new Set(["ArrowLeft", "ArrowRight", "Home", "End", "Delete"]);

/** Ctrl-combos that belong to the text field when it has content. */
const NATIVE_EDIT_KEYS = new Set(["a", "c", "v", "x", "z", "y", "arrowleft", "arrowright", "backspace", "delete"]);

/** A binding made of one printable character ("p", "c", "/", "1"). */
const isSingleChar = (combo) => typeof combo === "string" && combo.length === 1;

/** Where keyboard focus currently is, as far as key routing is concerned. */
function focusKind(el) {
    if (!el || el === document.body) return "none";
    if (el.classList?.contains("search-input")) return "search";
    const tag = el.tagName;
    if (tag === "INPUT" || tag === "TEXTAREA" || tag === "SELECT" || el.isContentEditable) return "input";
    if (tag === "BUTTON" || tag === "A" || tag === "SUMMARY") return "control";
    return "none";
}

function findAction(e, table, accept = () => true) {
    const combo = eventToCombo(e);
    for (const [action, bound] of Object.entries(table)) {
        if (bound === combo && accept(bound)) return action;
    }
    return null;
}

/**
 * Map a keydown event to an action. Pure apart from reading
 * `document.activeElement` and the two-key vim state in `lastKeyRef`.
 *
 * Routing rules:
 *  - Ctrl+Tab / Ctrl+Shift+Tab and Ctrl+1..6 switch tabs from anywhere.
 *  - In another text field (snippet editor, tag input…) only Escape is ours.
 *  - In the search box, typing always types. Single-character bindings never
 *    fire; arrows, Page keys and Enter still drive the list. Left/Right/
 *    Home/End/Delete stay with the text while there is text to edit.
 *  - Elsewhere every binding applies, and any other printable character is
 *    redirected into the search box.
 *
 * @returns {{ action: string, preventDefault: boolean } | null}
 */
export function resolveKeyEvent(e, { bindings, vimMode = false, lastKeyRef = { current: { key: "", time: 0 } } }) {
    const key = e.key;
    if (!key || e.isComposing) return null;
    const mod = e.ctrlKey || e.metaKey;
    const el = document.activeElement;
    const kind = focusKind(el);
    const hit = (action) => ({ action, preventDefault: true });

    if (e.ctrlKey && key === "Tab") return hit(e.shiftKey ? "tab_prev" : "tab_next");
    if (mod && !e.altKey && !e.shiftKey && /^[1-6]$/.test(key)) return hit(TAB_ACTIONS[Number(key) - 1]);
    if (mod && !e.altKey) {
        if (key === "+" || key === "=") return hit("zoom_in");
        if (key === "-") return hit("zoom_out");
        if (key === "0") return hit("zoom_reset");
    }

    if (kind === "input") {
        return key === "Escape" ? hit("blur_input") : null;
    }

    const printable = key.length === 1 && !mod && !e.altKey;

    if (kind === "search") {
        if (key === "Escape") return hit(vimMode ? "exit_search" : "close_window");
        if (printable || key === "Backspace") return null;
        const hasText = Boolean(el.value);
        if (hasText && !mod && TEXT_FIELD_KEYS.has(key)) return null;
        if (hasText && mod && NATIVE_EDIT_KEYS.has(key.toLowerCase())) return null;
        const action = findAction(e, bindings, (bound) => !isSingleChar(bound));
        return action ? hit(action) : null;
    }

    // A focused button or link keeps its own activation keys.
    if (kind === "control" && (key === "Enter" || key === " ")) return null;

    if (vimMode) {
        const now = Date.now();
        const last = lastKeyRef.current;
        if (printable && (key === "g" || key === "d")) {
            if (last.key === key && now - last.time < 500) {
                lastKeyRef.current = { key: "", time: 0 };
                return hit(key === "g" ? "select_first" : "delete_selected");
            }
            // First press of a two-key command: wait for the second.
            lastKeyRef.current = { key, time: now };
            return { action: "noop", preventDefault: true };
        }
        lastKeyRef.current = { key, time: now };
        const vimAction = findAction(e, VIM_BINDINGS);
        if (vimAction) return hit(vimAction);
    }

    const action = findAction(e, bindings);
    if (action) return hit(action);

    // Start typing anywhere → it lands in the search box.
    if (printable && key !== " " && !vimMode) return { action: "type_to_search", preventDefault: false };

    return null;
}

export function KeybindingProvider({ children }) {
    const [bindings, setBindings] = useState(loadBindings);

    const [vimMode, setVimMode] = useState(() => {
        return localStorage.getItem(VIM_MODE_STORAGE_KEY) === "true";
    });

    // Vim mode state: "normal" or "insert" (insert = search bar focused)
    const [vimState, setVimState] = useState("normal");

    // For multi-key combos like "gg" and "dd"
    const lastKeyRef = useRef({ key: "", time: 0 });

    // Persist only what differs from the defaults, so a default that
    // changes in a later version reaches everyone who never customised it.
    useEffect(() => {
        localStorage.setItem(KEYBINDING_STORAGE_KEY, JSON.stringify(customBindings(bindings)));
    }, [bindings]);

    useEffect(() => {
        localStorage.setItem(VIM_MODE_STORAGE_KEY, String(vimMode));
    }, [vimMode]);

    // Track whether search is focused (vim "insert" state)
    const handleSearchFocus = useCallback(() => setVimState("insert"), []);
    const handleSearchBlur = useCallback(() => setVimState("normal"), []);

    /**
     * Get the effective binding for an action, considering vim mode.
     */
    const getBinding = useCallback(
        (action) => {
            if (vimMode && VIM_BINDINGS[action]) {
                return VIM_BINDINGS[action];
            }
            return bindings[action] || DEFAULT_BINDINGS[action];
        },
        [bindings, vimMode]
    );

    /**
     * Update a single keybinding.
     */
    const setBinding = useCallback((action, combo) => {
        setBindings((prev) => ({ ...prev, [action]: combo }));
    }, []);

    /**
     * Reset all bindings to defaults.
     */
    const resetBindings = useCallback(() => {
        setBindings({ ...DEFAULT_BINDINGS });
    }, []);

    /**
     * Check if a combo conflicts with an existing binding.
     * Returns the conflicting action name or null.
     */
    const findConflict = useCallback(
        (combo, excludeAction) => {
            for (const [action, bound] of Object.entries(bindings)) {
                if (action !== excludeAction && bound === combo) return action;
            }
            return null;
        },
        [bindings]
    );

    /** Resolve a keyboard event to `{ action, preventDefault }` or null. */
    const resolveAction = useCallback(
        (e) => resolveKeyEvent(e, { bindings, vimMode, lastKeyRef }),
        [bindings, vimMode]
    );

    return (
        <KeybindingContext.Provider
            value={{
                bindings,
                vimMode,
                vimState,
                setVimMode,
                setVimState,
                getBinding,
                setBinding,
                resetBindings,
                findConflict,
                resolveAction,
                handleSearchFocus,
                handleSearchBlur,
                DEFAULT_BINDINGS,
                VIM_BINDINGS,
                eventToCombo,
            }}
        >
            {children}
        </KeybindingContext.Provider>
    );
}

export function useKeybindings() {
    const ctx = useContext(KeybindingContext);
    if (!ctx) throw new Error("useKeybindings must be used within <KeybindingProvider>");
    return ctx;
}

/** All bindable actions grouped by category. */
export const KEYBINDING_ACTIONS = {
    Navigation: [
        { action: "select_next", label: "keybind.select_next" },
        { action: "select_prev", label: "keybind.select_prev" },
        { action: "select_first", label: "keybind.select_first" },
        { action: "select_last", label: "keybind.select_last" },
        { action: "page_down", label: "keybind.page_down" },
        { action: "page_up", label: "keybind.page_up" },
    ],
    Actions: [
        { action: "paste_selected", label: "keybind.paste_selected" },
        { action: "delete_selected", label: "keybind.delete_selected" },
        { action: "pin_selected", label: "keybind.pin_selected" },
        { action: "copy_selected", label: "keybind.copy_selected" },
        { action: "search_focus", label: "keybind.search_focus" },
        { action: "close_window", label: "keybind.close_window" },
        { action: "toggle_preview", label: "keybind.toggle_preview" },
        { action: "context_menu", label: "keybind.context_menu" },
        { action: "select_all", label: "keybind.select_all" },
        { action: "clear_search", label: "keybind.clear_search" },
        { action: "show_cheatsheet", label: "keybind.show_cheatsheet" },
    ],
    Tabs: [
        { action: "tab_clipboard", label: "keybind.tab_clipboard" },
        { action: "tab_emojis", label: "keybind.tab_emojis" },
        { action: "tab_symbols", label: "keybind.tab_symbols" },
        { action: "tab_gifs", label: "keybind.tab_gifs" },
        { action: "tab_snippets", label: "keybind.tab_snippets" },
        { action: "tab_colors", label: "keybind.tab_colors" },
    ],
};
