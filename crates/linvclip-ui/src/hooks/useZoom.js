import { useCallback } from "react";
import { useConfig, clampZoom, ZOOM_STEP, ZOOM_DEFAULT } from "../contexts/ConfigContext.jsx";

/**
 * UI zoom, as a percentage (50–200).
 *
 * The value lives in the config (`ui.zoom`); ConfigProvider applies it to the
 * root font size, so every rem-based dimension scales with it. This hook only
 * exposes the value and the ways to change it.
 */
export function useZoom() {
    const { ui, updateUi } = useConfig();
    const zoom = clampZoom(ui.zoom);

    const setZoom = useCallback((val) => updateUi({ zoom: clampZoom(val) }), [updateUi]);
    const zoomIn = useCallback(() => updateUi({ zoom: clampZoom(zoom + ZOOM_STEP) }), [updateUi, zoom]);
    const zoomOut = useCallback(() => updateUi({ zoom: clampZoom(zoom - ZOOM_STEP) }), [updateUi, zoom]);
    const zoomReset = useCallback(() => updateUi({ zoom: ZOOM_DEFAULT }), [updateUi]);

    return { zoom, setZoom, zoomIn, zoomOut, zoomReset };
}
