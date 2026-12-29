import { useCallback, useEffect, useRef, useSyncExternalStore } from "react";

/**
 * Tiny module-level registry of what is open on top of the main view.
 *
 *  - The modal stack lets the global key handler stand down while any dialog,
 *    panel or menu is open, and lets only the top-most one react to Escape.
 *  - The pin count says whether something that must survive the window losing
 *    focus is open (settings, editors, confirmations); App mirrors it to the
 *    backend with `set_overlay_pinned`.
 */

let stack = [];
let pins = 0;
let nextId = 1;
const listeners = new Set();

function notify() {
    listeners.forEach((l) => l());
}

function subscribe(listener) {
    listeners.add(listener);
    return () => listeners.delete(listener);
}

export function hasOpenModal() {
    return stack.length > 0;
}

/**
 * Register the calling component as an open layer while `active`.
 * Returns `isTop()`, true when it is the top-most layer.
 */
export function useModalLayer(active = true) {
    const idRef = useRef(0);
    useEffect(() => {
        if (!active) return undefined;
        const id = nextId++;
        idRef.current = id;
        stack.push(id);
        notify();
        return () => {
            stack = stack.filter((x) => x !== id);
            notify();
        };
    }, [active]);
    return useCallback(() => stack[stack.length - 1] === idRef.current, []);
}

/** Keep the overlay window from auto-hiding while `active` is true. */
export function usePinOverlay(active = true) {
    useEffect(() => {
        if (!active) return undefined;
        pins += 1;
        notify();
        return () => {
            pins -= 1;
            notify();
        };
    }, [active]);
}

export function useOverlayPinned() {
    return useSyncExternalStore(subscribe, () => pins > 0, () => false);
}

export function useAnyModalOpen() {
    return useSyncExternalStore(subscribe, () => stack.length > 0, () => false);
}

/** Test helper. */
export function resetOverlayStore() {
    stack = [];
    pins = 0;
    notify();
}
