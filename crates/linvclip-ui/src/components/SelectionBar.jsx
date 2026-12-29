import { invoke } from "@tauri-apps/api/core";
import { useTranslation } from "../i18n/index.jsx";
import Icon from "./Icon.jsx";

function SelectionBar({ selectedIds, items, onClearSelection, onItemsChanged, onToast, onConfirm }) {
    const { t } = useTranslation();
    const count = selectedIds.size;

    const handleBulkPin = async (pinned) => {
        try {
            await invoke("bulk_pin", { ids: [...selectedIds], pinned });
            onItemsChanged();
            onClearSelection();
            onToast(pinned ? t("selection.pinned") : t("selection.unpinned"), "success");
        } catch (err) {
            onToast(String(err), "error");
        }
    };

    const handleBulkDelete = () => {
        const ids = [...selectedIds];
        onConfirm({
            message: t("confirm.bulk_delete"),
            onConfirm: async () => {
                try {
                    await invoke("bulk_delete", { ids });
                    onItemsChanged();
                    onClearSelection();
                    onToast(t("selection.deleted"), "success");
                } catch (err) {
                    onToast(String(err), "error");
                }
            },
        });
    };

    const handleMerge = async () => {
        // Merge selected text items into one clipboard entry
        const textItems = items.filter(
            (it) => selectedIds.has(it.id) && ["plain_text", "html", "uri"].includes(it.content_type)
        );
        if (textItems.length < 2) {
            onToast(t("selection.merge_need_two"), "info");
            return;
        }
        const merged = textItems.map((it) => it.preview_text || it.content).join("\n");
        try {
            await invoke("paste_raw_text", { text: merged });
            onClearSelection();
            onToast(t("selection.merged"), "success");
        } catch (err) {
            onToast(String(err), "error");
        }
    };

    if (count === 0) return null;

    const action = (icon, label, onClick, extra = "") => (
        <button type="button" className={`icon-btn ${extra}`} onClick={onClick} title={label} aria-label={label}>
            <Icon name={icon} />
        </button>
    );

    return (
        <div className="selection-bar" role="toolbar" aria-label={t("selection.count").replace("{n}", count)}>
            <span className="selection-count">{t("selection.count").replace("{n}", count)}</span>
            <div className="selection-actions">
                {action("pin", t("selection.pin_all"), () => handleBulkPin(true))}
                {action("pinOff", t("selection.unpin_all"), () => handleBulkPin(false))}
                {action("merge", t("selection.merge"), handleMerge)}
                {action("trash", t("selection.delete_all"), handleBulkDelete, "icon-btn-danger")}
                {action("x", t("selection.clear"), onClearSelection)}
            </div>
        </div>
    );
}

export default SelectionBar;
