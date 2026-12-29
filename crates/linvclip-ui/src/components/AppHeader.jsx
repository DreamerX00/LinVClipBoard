import { invoke } from "@tauri-apps/api/core";
import { useTranslation } from "../i18n/index.jsx";
import Icon from "./Icon.jsx";

/**
 * A press on the title bar starts a window drag (data-tauri-drag-region).
 * On Wayland the compositor takes keyboard focus for the duration of the
 * move; tell the backend so that focus loss does not close the overlay.
 */
function announceDrag(e) {
    if (e.button === 0 && e.target.hasAttribute?.("data-tauri-drag-region")) {
        invoke("overlay_drag_started").catch(() => {});
    }
}

function AppHeader({ onOpenSettings, onClearAll, showPreview, onTogglePreview, onClose }) {
    const { t } = useTranslation();

    return (
        <header className="app-header" data-tauri-drag-region onMouseDown={announceDrag}>
            <div className="app-header-left" data-tauri-drag-region>
                <Icon name="clipboard" className="app-header-icon" />
                <h1 className="app-header-title" data-tauri-drag-region>{t("app.title")}</h1>
            </div>
            {/* Clicking a header button must not take keyboard focus from the search box. */}
            <div className="app-header-actions" onMouseDown={(e) => e.preventDefault()}>
                <button
                    type="button"
                    className={`icon-btn${showPreview ? " icon-btn-active" : ""}`}
                    onClick={onTogglePreview}
                    title={t("preview.toggle")}
                    aria-label={t("preview.toggle")}
                    aria-pressed={showPreview}
                >
                    <Icon name="panel" />
                </button>
                <button
                    type="button"
                    className="icon-btn icon-btn-danger"
                    onClick={onClearAll}
                    title={t("header.clear_all")}
                    aria-label={t("header.clear_all")}
                >
                    <Icon name="trash" />
                </button>
                <button
                    type="button"
                    className="icon-btn"
                    onClick={onOpenSettings}
                    title={t("settings.title")}
                    aria-label={t("settings.title")}
                >
                    <Icon name="settings" />
                </button>
                <button
                    type="button"
                    className="icon-btn"
                    onClick={onClose}
                    title={t("header.close")}
                    aria-label={t("header.close")}
                >
                    <Icon name="x" />
                </button>
            </div>
        </header>
    );
}

export default AppHeader;
