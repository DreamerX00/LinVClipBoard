/**
 * Global-shortcut strings as the backend expects them: modifiers from
 * Ctrl, Alt, Shift, Super joined by "+", then exactly one key — an uppercase
 * letter, a digit, F1..F12, Space, or a punctuation character.
 * Examples: "Ctrl+/", "Super+V", "Ctrl+Shift+V", "Alt+Space".
 */

const PUNCTUATION_BY_CODE = {
    Slash: "/",
    Backslash: "\\",
    Comma: ",",
    Period: ".",
    Semicolon: ";",
    Quote: "'",
    BracketLeft: "[",
    BracketRight: "]",
    Minus: "-",
    Equal: "=",
    Backquote: "`",
};

const MODIFIER_KEYS = new Set(["Control", "Alt", "Shift", "Meta", "OS", "Super", "AltGraph"]);

/** The unshifted key name for an event, or null if it cannot be a shortcut key. */
function keyFromEvent(e) {
    const code = e.code || "";
    if (/^Key[A-Z]$/.test(code)) return code.slice(3);
    if (/^Digit[0-9]$/.test(code)) return code.slice(5);
    if (/^F([1-9]|1[0-2])$/.test(code)) return code;
    if (code === "Space") return "Space";
    if (PUNCTUATION_BY_CODE[code]) return PUNCTUATION_BY_CODE[code];
    // No usable `code` (some IMEs / synthetic events): fall back to `key`.
    const key = e.key || "";
    if (/^[a-zA-Z]$/.test(key)) return key.toUpperCase();
    if (/^[0-9]$/.test(key)) return key;
    if (/^F([1-9]|1[0-2])$/.test(key)) return key;
    if (key === " ") return "Space";
    if (key.length === 1 && /[^\sA-Za-z0-9+]/.test(key)) return key;
    return null;
}

/**
 * Turn a keydown event into a shortcut string.
 * @returns {{ shortcut: string|null, reason: null|"modifier_only"|"no_modifier"|"unsupported" }}
 */
export function shortcutFromEvent(e) {
    if (MODIFIER_KEYS.has(e.key)) return { shortcut: null, reason: "modifier_only" };
    const key = keyFromEvent(e);
    if (!key) return { shortcut: null, reason: "unsupported" };
    const mods = [];
    if (e.ctrlKey) mods.push("Ctrl");
    if (e.altKey) mods.push("Alt");
    if (e.shiftKey) mods.push("Shift");
    if (e.metaKey) mods.push("Super");
    if (mods.length === 0) return { shortcut: null, reason: "no_modifier" };
    return { shortcut: [...mods, key].join("+"), reason: null };
}

/** Split a shortcut string into display parts ("Super" reads "Win" on Windows). */
export function shortcutParts(shortcut, os) {
    if (!shortcut) return [];
    // The key itself may be "+", so split on "+" only between tokens.
    const parts = shortcut.split(/\+(?=.)/);
    return parts.map((p) => (p === "Super" && os === "windows" ? "Win" : p));
}
