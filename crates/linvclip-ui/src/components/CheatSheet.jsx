import { useEffect } from "react";
import { useTranslation } from "../i18n/index.jsx";
import { useKeybindings, KEYBINDING_ACTIONS } from "../contexts/KeybindingContext.jsx";
import Modal from "./Modal.jsx";
import Icon from "./Icon.jsx";

const CATEGORY_KEYS = {
    Navigation: "keybind.cat_navigation",
    Actions: "keybind.cat_actions",
    Tabs: "keybind.cat_tabs",
};

function Keys({ combo }) {
    if (!combo) return <span className="cs-key-none">—</span>;
    // Sequences like "gg" / "dd" are two presses, not a chord.
    const sequence = /^[a-z]{2}$/.test(combo);
    const parts = sequence ? combo.split("") : combo.split(/\+(?=.)/);
    return parts.map((part, i) => (
        <span key={i} className="cs-key-part">
            {i > 0 && !sequence && <span className="cs-key-sep">+</span>}
            <kbd>{part}</kbd>
        </span>
    ));
}

/**
 * Cheat sheet overlay showing all active keybindings.
 * Triggered by ? (vim) or F1 (standard).
 */
function CheatSheet({ onClose }) {
    const { t } = useTranslation();
    const { getBinding, vimMode } = useKeybindings();

    useEffect(() => {
        const handleKey = (e) => {
            if (e.key === "?") {
                e.preventDefault();
                onClose();
            }
        };
        document.addEventListener("keydown", handleKey, true);
        return () => document.removeEventListener("keydown", handleKey, true);
    }, [onClose]);

    const row = (label, combo) => (
        <div key={label} className="cs-row">
            <span className="cs-action">{label}</span>
            <span className="cs-binding"><Keys combo={combo} /></span>
        </div>
    );

    return (
        <Modal className="cheatsheet" label={t("vim.cheatsheet_title")} onClose={onClose} persistent={false}>
            <div className="modal-header" data-tauri-drag-region>
                <Icon name="keyboard" />
                <h2 className="modal-title" data-tauri-drag-region>{t("vim.cheatsheet_title")}</h2>
                {vimMode && <span className="badge badge-accent">VIM</span>}
                <button type="button" className="icon-btn" onClick={onClose} aria-label={t("update.close")} data-autofocus>
                    <Icon name="x" />
                </button>
            </div>
            <div className="cheatsheet-body scroll-area">
                {Object.entries(KEYBINDING_ACTIONS).map(([category, actions]) => (
                    <section key={category} className="cs-category">
                        <h3 className="section-label">{t(CATEGORY_KEYS[category])}</h3>
                        {actions.map(({ action, label }) => row(t(label), getBinding(action)))}
                    </section>
                ))}

                <section className="cs-category">
                    <h3 className="section-label">{t("keybind.cat_tabs")}</h3>
                    {row(t("keybind.next_tab"), "Ctrl+Tab")}
                    {row(t("keybind.prev_tab"), "Ctrl+Shift+Tab")}
                    {row(t("keybind.jump_tab"), "Ctrl+1…6")}
                </section>

                {vimMode && (
                    <section className="cs-category">
                        <h3 className="section-label">Vim</h3>
                        {row(t("keybind.select_first"), "gg")}
                        {row(t("keybind.delete_selected"), "dd")}
                        {row(t("keybind.toggle_select"), "v")}
                    </section>
                )}

                <section className="cs-category">
                    <h3 className="section-label">{t("keybind.cat_zoom")}</h3>
                    {row(t("keybind.zoom_in"), "Ctrl++")}
                    {row(t("keybind.zoom_out"), "Ctrl+-")}
                    {row(t("keybind.zoom_reset"), "Ctrl+0")}
                </section>
            </div>
        </Modal>
    );
}

export default CheatSheet;
