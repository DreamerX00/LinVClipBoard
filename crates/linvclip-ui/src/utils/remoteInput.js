/**
 * Replays input that the backend captured for the overlay while it is shown
 * without keyboard focus (Windows, over the taskbar Search / Start).
 *
 * In that mode a real click would activate the overlay and close Search, so
 * the backend swallows clicks on the overlay and the navigation keys with
 * low-level hooks and sends them here as `overlay-remote-input` events:
 *
 *   { kind: "click" | "contextmenu", x, y }   physical pixels from the
 *                                             web view's top-left corner
 *   { kind: "key", key }                      a KeyboardEvent.key value
 *
 * They are dispatched as ordinary DOM events, so every existing handler
 * (React onClick / onContextMenu, the keybinding listener on `document`)
 * works unchanged.
 */

function mouseInit(x, y, button) {
    return {
        bubbles: true,
        cancelable: true,
        composed: true,
        clientX: x,
        clientY: y,
        screenX: x,
        screenY: y,
        button,
        buttons: button === 2 ? 2 : 1,
    };
}

function firePointer(target, win, type, init) {
    const Pointer = win.PointerEvent;
    if (typeof Pointer !== "function") return;
    target.dispatchEvent(new Pointer(type, { ...init, pointerId: 1, pointerType: "mouse", isPrimary: true }));
}

/**
 * Perform `input` in `doc`. Returns the element that received it (the
 * focused element for keys), or null when there was nothing to receive it.
 */
export function replayRemoteInput(input, doc = document, win = window) {
    if (!input || typeof input !== "object") return null;

    if (input.kind === "key") {
        if (typeof input.key !== "string") return null;
        const target = doc.activeElement || doc.body;
        const init = { key: input.key, code: input.key, bubbles: true, cancelable: true, composed: true };
        target.dispatchEvent(new win.KeyboardEvent("keydown", init));
        target.dispatchEvent(new win.KeyboardEvent("keyup", init));
        return target;
    }

    if (!Number.isFinite(input.x) || !Number.isFinite(input.y)) return null;
    // devicePixelRatio is the display scale: app zoom only changes the root
    // font size, not the page zoom.
    const ratio = win.devicePixelRatio || 1;
    const x = input.x / ratio;
    const y = input.y / ratio;
    const target = doc.elementFromPoint(x, y);
    if (!target) return null;

    if (input.kind === "contextmenu") {
        const init = mouseInit(x, y, 2);
        firePointer(target, win, "pointerdown", init);
        target.dispatchEvent(new win.MouseEvent("mousedown", init));
        firePointer(target, win, "pointerup", { ...init, buttons: 0 });
        target.dispatchEvent(new win.MouseEvent("mouseup", { ...init, buttons: 0 }));
        target.dispatchEvent(new win.MouseEvent("contextmenu", init));
        return target;
    }

    if (input.kind === "click") {
        const init = mouseInit(x, y, 0);
        firePointer(target, win, "pointerdown", init);
        target.dispatchEvent(new win.MouseEvent("mousedown", init));
        // Text fields and buttons expect focus from a press.
        target.closest?.("input, textarea, button, select, [tabindex]")?.focus?.({ preventScroll: true });
        firePointer(target, win, "pointerup", { ...init, buttons: 0 });
        target.dispatchEvent(new win.MouseEvent("mouseup", { ...init, buttons: 0 }));
        target.dispatchEvent(new win.MouseEvent("click", { ...init, buttons: 0, detail: 1 }));
        return target;
    }

    return null;
}
