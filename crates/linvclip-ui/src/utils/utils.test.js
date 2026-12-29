import { describe, it, expect } from "vitest";
import { filterItems, reconcileItems, parseTags } from "./items.js";
import { shortcutFromEvent, shortcutParts } from "./shortcut.js";
import { formatRelativeTime, dateGroup } from "./time.js";

const item = (id, extra = {}) => ({
    id, content_type: "plain_text", content: id, preview_text: id,
    created_at: "2026-01-01T00:00:00Z", pinned: false, tags: "[]", ...extra,
});

describe("filterItems", () => {
    const items = [item("a"), item("b", { content_type: "uri" }), item("c", { pinned: true }), item("d", { content_type: "image" })];
    it("returns the same array for 'all'", () => {
        expect(filterItems(items, "all")).toBe(items);
    });
    it("filters by type and by pinned", () => {
        expect(filterItems(items, "uri").map((i) => i.id)).toEqual(["b"]);
        expect(filterItems(items, "image").map((i) => i.id)).toEqual(["d"]);
        expect(filterItems(items, "text").map((i) => i.id)).toEqual(["a", "c"]);
        expect(filterItems(items, "pinned").map((i) => i.id)).toEqual(["c"]);
    });
});

describe("reconcileItems", () => {
    it("returns the previous array when nothing changed", () => {
        const prev = [item("a"), item("b")];
        expect(reconcileItems(prev, [item("a"), item("b")])).toBe(prev);
    });
    it("keeps object identity for unchanged items and replaces changed ones", () => {
        const prev = [item("a"), item("b")];
        const next = reconcileItems(prev, [item("new"), item("a"), item("b", { pinned: true })]);
        expect(next).not.toBe(prev);
        expect(next[1]).toBe(prev[0]);
        expect(next[2]).not.toBe(prev[1]);
        expect(next[2].pinned).toBe(true);
    });
    it("notices removals and reordering", () => {
        const prev = [item("a"), item("b")];
        expect(reconcileItems(prev, [item("a")])).toHaveLength(1);
        const swapped = reconcileItems(prev, [item("b"), item("a")]);
        expect(swapped.map((i) => i.id)).toEqual(["b", "a"]);
        expect(swapped[0]).toBe(prev[1]);
    });
});

describe("parseTags", () => {
    it("tolerates bad input", () => {
        expect(parseTags({ tags: '["x","y"]' })).toEqual(["x", "y"]);
        expect(parseTags({ tags: "nope" })).toEqual([]);
        expect(parseTags({})).toEqual([]);
        expect(parseTags({ tags: '{"a":1}' })).toEqual([]);
    });
});

describe("shortcutFromEvent", () => {
    const ev = (init) => ({ key: "", code: "", ctrlKey: false, altKey: false, shiftKey: false, metaKey: false, ...init });

    it("builds backend-format strings with modifiers in Ctrl, Alt, Shift, Super order", () => {
        expect(shortcutFromEvent(ev({ key: "/", code: "Slash", ctrlKey: true })).shortcut).toBe("Ctrl+/");
        expect(shortcutFromEvent(ev({ key: "v", code: "KeyV", metaKey: true })).shortcut).toBe("Super+V");
        expect(shortcutFromEvent(ev({ key: "V", code: "KeyV", ctrlKey: true, shiftKey: true })).shortcut).toBe("Ctrl+Shift+V");
        expect(shortcutFromEvent(ev({ key: " ", code: "Space", altKey: true })).shortcut).toBe("Alt+Space");
        expect(shortcutFromEvent(ev({ key: "F5", code: "F5", metaKey: true, shiftKey: true, altKey: true, ctrlKey: true })).shortcut)
            .toBe("Ctrl+Alt+Shift+Super+F5");
    });
    it("uses the unshifted key, not the shifted character", () => {
        expect(shortcutFromEvent(ev({ key: "?", code: "Slash", ctrlKey: true, shiftKey: true })).shortcut).toBe("Ctrl+Shift+/");
        expect(shortcutFromEvent(ev({ key: "!", code: "Digit1", altKey: true, shiftKey: true })).shortcut).toBe("Alt+Shift+1");
    });
    it("requires at least one modifier", () => {
        expect(shortcutFromEvent(ev({ key: "v", code: "KeyV" }))).toEqual({ shortcut: null, reason: "no_modifier" });
    });
    it("ignores bare modifier presses and unsupported keys", () => {
        expect(shortcutFromEvent(ev({ key: "Control", code: "ControlLeft", ctrlKey: true })).reason).toBe("modifier_only");
        expect(shortcutFromEvent(ev({ key: "Meta", code: "MetaLeft", metaKey: true })).reason).toBe("modifier_only");
        expect(shortcutFromEvent(ev({ key: "ArrowUp", code: "ArrowUp", ctrlKey: true })).reason).toBe("unsupported");
    });
    it("splits for display and names Super per platform", () => {
        expect(shortcutParts("Super+V", "windows")).toEqual(["Win", "V"]);
        expect(shortcutParts("Super+V", "linux")).toEqual(["Super", "V"]);
        expect(shortcutParts("Ctrl++", "linux")).toEqual(["Ctrl", "+"]);
        expect(shortcutParts("", "linux")).toEqual([]);
    });
});

describe("time helpers", () => {
    const now = new Date(2026, 5, 15, 12, 0, 0).getTime();
    const ago = (ms) => new Date(now - ms).toISOString();

    it("formats same-day times relatively", () => {
        expect(formatRelativeTime(ago(10_000), now)).toBe("now");
        expect(formatRelativeTime(ago(5 * 60_000), now)).toBe("5m");
        expect(formatRelativeTime(ago(3 * 3_600_000), now)).toBe("3h");
        expect(formatRelativeTime("garbage", now)).toBe("");
        expect(formatRelativeTime(null, now)).toBe("");
    });
    it("uses a date (not a bare time) for older items outside a day header", () => {
        const text = formatRelativeTime(ago(3 * 86_400_000), now, "en-US");
        expect(text).toMatch(/Jun 12/);
        expect(formatRelativeTime(ago(3 * 86_400_000), now, "en-US", { underDayHeader: true })).toMatch(/12:00/);
    });
    it("groups by pinned / today / yesterday / date", () => {
        expect(dateGroup({ pinned: true, created_at: ago(0) }, now).kind).toBe("pinned");
        expect(dateGroup({ pinned: false, created_at: ago(3_600_000) }, now).kind).toBe("today");
        expect(dateGroup({ pinned: false, created_at: ago(20 * 3_600_000) }, now).kind).toBe("yesterday");
        const older = dateGroup({ pinned: false, created_at: ago(10 * 86_400_000) }, now, "en-US");
        expect(older.kind).toBe("date");
        expect(older.label).toMatch(/Jun 5/);
        const a = dateGroup({ pinned: false, created_at: ago(10 * 86_400_000) }, now);
        const b = dateGroup({ pinned: false, created_at: ago(10 * 86_400_000 + 60_000) }, now);
        expect(a.key).toBe(b.key);
    });
});
