import { invoke } from "@tauri-apps/api/core";

/**
 * Window dragging for the frameless window.
 *
 * Elements marked `data-tauri-drag-region` move the window when pressed
 * (Tauri handles the press itself). The main header has one, and so does
 * every dialog header — the full-window Settings panel covers the main
 * header, so without its own region the window could not be moved while
 * Settings was open.
 *
 * On Wayland the compositor takes keyboard focus for the duration of a
 * move; `announceDrag` tells the backend so that focus loss does not close
 * the overlay. Attach it as `onMouseDown` on (an ancestor of) a drag region.
 */
export function announceDrag(e) {
    if (e.button === 0 && e.target.hasAttribute?.("data-tauri-drag-region")) {
        invoke("overlay_drag_started").catch(() => {});
    }
}
