import { useEffect } from "react";
import { getCurrentWindow } from "@tauri-apps/api/window";
import { LogicalSize } from "@tauri-apps/api/dpi";
import { WINDOW_LIMITS } from "../contexts/ConfigContext.jsx";

/**
 * The only place the frontend resizes the Tauri window.
 *
 * Size = configured list size (`ui.window_width` × `ui.window_height`) plus
 * the preview pane's width while it is open. Runs when any of those change,
 * and not before the config has loaded, so there is never a resize to
 * default values followed by a second one. Layout itself is fluid; this only
 * asks the window manager for a size.
 */
export function useWindowSize({ ready, width, height, previewOpen, previewWidth }) {
    useEffect(() => {
        if (!ready) return undefined;
        const w = Math.min(WINDOW_LIMITS.maxW, Math.max(WINDOW_LIMITS.minW, width + (previewOpen ? previewWidth : 0)));
        const h = Math.min(WINDOW_LIMITS.maxH, Math.max(WINDOW_LIMITS.minH, height));
        let cancelled = false;
        // Coalesce slider drags into one resize.
        const timer = setTimeout(async () => {
            if (cancelled) return;
            try {
                await getCurrentWindow().setSize(new LogicalSize(w, h));
            } catch (err) {
                console.error("Window resize failed:", err);
            }
        }, 60);
        return () => {
            cancelled = true;
            clearTimeout(timer);
        };
    }, [ready, width, height, previewOpen, previewWidth]);
}
