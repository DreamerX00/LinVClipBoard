import { describe, it, expect, vi, afterEach } from "vitest";
import { replayRemoteInput } from "./remoteInput.js";

afterEach(() => {
    document.body.innerHTML = "";
    vi.restoreAllMocks();
});

function stubDpr(value) {
    vi.spyOn(window, "devicePixelRatio", "get").mockReturnValue(value);
}

describe("replayRemoteInput", () => {
    it("clicks the element under the point, scaled by devicePixelRatio", () => {
        document.body.innerHTML = `<button id="b">x</button>`;
        const button = document.getElementById("b");
        const onClick = vi.fn();
        const onDown = vi.fn();
        button.addEventListener("click", onClick);
        button.addEventListener("mousedown", onDown);
        stubDpr(1.5);
        document.elementFromPoint = vi.fn(() => button);

        const target = replayRemoteInput({ kind: "click", x: 150, y: 30 });

        expect(target).toBe(button);
        expect(document.elementFromPoint).toHaveBeenCalledWith(100, 20);
        expect(onDown).toHaveBeenCalledTimes(1);
        expect(onClick).toHaveBeenCalledTimes(1);
        expect(onClick.mock.calls[0][0].clientX).toBe(100);
        expect(document.activeElement).toBe(button);
    });

    it("opens the context menu with a contextmenu event", () => {
        document.body.innerHTML = `<div id="row">row</div>`;
        const row = document.getElementById("row");
        const onMenu = vi.fn();
        const onClick = vi.fn();
        row.addEventListener("contextmenu", onMenu);
        row.addEventListener("click", onClick);
        stubDpr(1);
        document.elementFromPoint = vi.fn(() => row);

        replayRemoteInput({ kind: "contextmenu", x: 5, y: 6 });

        expect(onMenu).toHaveBeenCalledTimes(1);
        expect(onMenu.mock.calls[0][0].button).toBe(2);
        expect(onClick).not.toHaveBeenCalled();
    });

    it("sends keys to the focused element so document listeners see them", () => {
        document.body.innerHTML = `<input id="q" />`;
        const input = document.getElementById("q");
        input.focus();
        const seen = [];
        const listener = (e) => seen.push([e.type, e.key, e.target]);
        document.addEventListener("keydown", listener, true);
        document.addEventListener("keyup", listener, true);

        replayRemoteInput({ kind: "key", key: "ArrowDown" });

        document.removeEventListener("keydown", listener, true);
        document.removeEventListener("keyup", listener, true);
        expect(seen).toEqual([
            ["keydown", "ArrowDown", input],
            ["keyup", "ArrowDown", input],
        ]);
    });

    it("ignores malformed input and empty space", () => {
        document.elementFromPoint = vi.fn(() => null);
        expect(replayRemoteInput(null)).toBeNull();
        expect(replayRemoteInput({ kind: "click", x: "a", y: 1 })).toBeNull();
        expect(replayRemoteInput({ kind: "key", key: 3 })).toBeNull();
        expect(replayRemoteInput({ kind: "click", x: 1, y: 1 })).toBeNull();
        expect(replayRemoteInput({ kind: "wheel", x: 1, y: 1 })).toBeNull();
    });
});
