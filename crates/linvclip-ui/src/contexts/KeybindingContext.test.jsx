import { describe, it, expect, afterEach } from "vitest";
import { resolveKeyEvent, eventToCombo } from "./KeybindingContext.jsx";

const BINDINGS = {
    select_next: "ArrowDown",
    select_prev: "ArrowUp",
    select_first: "Home",
    select_last: "End",
    page_down: "PageDown",
    page_up: "PageUp",
    paste_selected: "Enter",
    delete_selected: "Delete",
    pin_selected: "p",
    copy_selected: "c",
    search_focus: "/",
    close_window: "Escape",
    toggle_preview: "ArrowRight",
    close_preview: "ArrowLeft",
    select_all: "Ctrl+a",
    clear_search: "Ctrl+l",
    tab_clipboard: "1",
    show_cheatsheet: "Ctrl+/",
};

const key = (k, init = {}) => ({ key: k, ctrlKey: false, metaKey: false, altKey: false, shiftKey: false, ...init });
const resolve = (e, opts = {}) => resolveKeyEvent(e, { bindings: BINDINGS, ...opts });
const action = (e, opts) => resolve(e, opts)?.action ?? null;

function focusInput({ className = "", value = "", tag = "input" } = {}) {
    const el = document.createElement(tag);
    el.className = className;
    if (tag !== "button") el.value = value;
    document.body.appendChild(el);
    el.focus();
    return el;
}

afterEach(() => {
    document.body.innerHTML = "";
});

describe("resolveKeyEvent – search box focused", () => {
    it("arrows, Page keys and Enter still drive the list", () => {
        focusInput({ className: "search-input" });
        expect(action(key("ArrowDown"))).toBe("select_next");
        expect(action(key("ArrowUp"))).toBe("select_prev");
        expect(action(key("PageDown"))).toBe("page_down");
        expect(action(key("PageUp"))).toBe("page_up");
        expect(action(key("Enter"))).toBe("paste_selected");
        expect(resolve(key("Enter")).preventDefault).toBe(true);
    });

    it("single-character bindings never fire while typing", () => {
        focusInput({ className: "search-input" });
        for (const k of ["p", "c", "/", "1", "x", " "]) {
            expect(action(key(k))).toBeNull();
        }
        focusInput({ className: "search-input", value: "abc" });
        expect(action(key("p"))).toBeNull();
        expect(action(key("Backspace"))).toBeNull();
    });

    it("leaves caret keys to a non-empty field, uses them for the list when it is empty", () => {
        focusInput({ className: "search-input", value: "abc" });
        for (const k of ["Home", "End", "ArrowLeft", "ArrowRight", "Delete"]) {
            expect(action(key(k))).toBeNull();
        }
        expect(action(key("a", { ctrlKey: true }))).toBeNull(); // native select-all
        document.body.innerHTML = "";
        focusInput({ className: "search-input", value: "" });
        expect(action(key("Home"))).toBe("select_first");
        expect(action(key("End"))).toBe("select_last");
        expect(action(key("Delete"))).toBe("delete_selected");
        expect(action(key("a", { ctrlKey: true }))).toBe("select_all");
    });

    it("Escape and Ctrl shortcuts work from the search box", () => {
        focusInput({ className: "search-input", value: "abc" });
        expect(action(key("Escape"))).toBe("close_window");
        expect(action(key("l", { ctrlKey: true }))).toBe("clear_search");
        expect(action(key("/", { ctrlKey: true }))).toBe("show_cheatsheet");
        expect(action(key("Escape"), { vimMode: true })).toBe("exit_search");
    });
});

describe("resolveKeyEvent – other inputs and controls", () => {
    it("only Escape is handled inside another text field", () => {
        focusInput({ className: "snippet-name" });
        for (const k of ["ArrowDown", "Enter", "Delete", "p", "PageDown"]) {
            expect(action(key(k))).toBeNull();
        }
        expect(action(key("Escape"))).toBe("blur_input");
        focusInput({ tag: "textarea" });
        expect(action(key("Enter"))).toBeNull();
    });

    it("a focused button keeps Enter and Space", () => {
        focusInput({ tag: "button" });
        expect(action(key("Enter"))).toBeNull();
        expect(action(key(" "))).toBeNull();
        expect(action(key("ArrowDown"))).toBe("select_next");
    });
});

describe("resolveKeyEvent – no input focused", () => {
    it("bindings apply, including single letters", () => {
        expect(action(key("p"))).toBe("pin_selected");
        expect(action(key("c"))).toBe("copy_selected");
        expect(action(key("Enter"))).toBe("paste_selected");
    });

    it("any other printable character is redirected to the search box without being swallowed", () => {
        const result = resolve(key("x"));
        expect(result).toEqual({ action: "type_to_search", preventDefault: false });
        expect(action(key("É"))).toBe("type_to_search");
        expect(action(key("x", { ctrlKey: true }))).toBeNull();
        expect(action(key("x", { altKey: true }))).toBeNull();
    });

    it("vim mode: letters are commands, two-key sequences resolve", () => {
        const lastKeyRef = { current: { key: "", time: 0 } };
        const opts = { vimMode: true, lastKeyRef };
        expect(action(key("j"), opts)).toBe("select_next");
        expect(action(key("x"), opts)).toBeNull();
        expect(action(key("g"), opts)).toBe("noop");
        expect(action(key("g"), opts)).toBe("select_first");
        expect(action(key("d"), opts)).toBe("noop");
        expect(action(key("d"), opts)).toBe("delete_selected");
        expect(action(key("Enter"), opts)).toBe("paste_selected");
    });
});

describe("resolveKeyEvent – tab switching and zoom", () => {
    it("Ctrl+Tab / Ctrl+Shift+Tab / Ctrl+1..6 work from anywhere", () => {
        for (const setup of [() => {}, () => focusInput({ className: "search-input", value: "q" }), () => focusInput({ className: "other" })]) {
            document.body.innerHTML = "";
            setup();
            expect(action(key("Tab", { ctrlKey: true }))).toBe("tab_next");
            expect(action(key("Tab", { ctrlKey: true, shiftKey: true }))).toBe("tab_prev");
            expect(action(key("2", { ctrlKey: true }))).toBe("tab_emojis");
            expect(action(key("6", { ctrlKey: true }))).toBe("tab_colors");
            expect(action(key("=", { ctrlKey: true }))).toBe("zoom_in");
            expect(action(key("0", { ctrlKey: true }))).toBe("zoom_reset");
        }
    });
});

describe("eventToCombo", () => {
    it("normalises modifiers", () => {
        expect(eventToCombo(key("k", { ctrlKey: true, shiftKey: true }))).toBe("Ctrl+k");
        expect(eventToCombo(key("F10", { shiftKey: true }))).toBe("Shift+F10");
        expect(eventToCombo(key(" "))).toBe("Space");
    });
});

describe("stored keybindings", () => {
    afterEach(() => localStorage.clear());

    it("only customisations are persisted, and they survive a reload", async () => {
        const { customBindings, loadBindings } = await import("./KeybindingContext.jsx");
        const defaults = loadBindings();
        expect(customBindings(defaults)).toEqual({});

        const custom = customBindings({ ...defaults, pin_selected: "Ctrl+p" });
        expect(custom).toEqual({ pin_selected: "Ctrl+p" });

        localStorage.setItem("linvclip_keybindings", JSON.stringify(custom));
        const reloaded = loadBindings();
        expect(reloaded.pin_selected).toBe("Ctrl+p");
        expect(reloaded.paste_selected).toBe(defaults.paste_selected);
    });

    it("the old Ctrl+/ cheat-sheet default, written by earlier versions for everyone, follows the new default", async () => {
        const { loadBindings } = await import("./KeybindingContext.jsx");
        // Earlier versions stored the whole map, defaults included.
        localStorage.setItem(
            "linvclip_keybindings",
            JSON.stringify({ show_cheatsheet: "Ctrl+/", select_next: "ArrowDown", pin_selected: "x" })
        );
        const loaded = loadBindings();
        expect(loaded.show_cheatsheet).toBe("F1");
        expect(loaded.pin_selected).toBe("x");
    });

    it("corrupt storage falls back to the defaults", async () => {
        const { loadBindings } = await import("./KeybindingContext.jsx");
        localStorage.setItem("linvclip_keybindings", "{not json");
        expect(loadBindings().paste_selected).toBe("Enter");
    });

    it("F1 opens the cheat sheet even while the search box has focus", async () => {
        const { loadBindings } = await import("./KeybindingContext.jsx");
        focusInput({ className: "search-input" });
        const result = resolveKeyEvent(key("F1"), { bindings: loadBindings() });
        expect(result?.action).toBe("show_cheatsheet");
    });
});
