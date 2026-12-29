import { useState, useEffect } from "react";
import { invoke } from "@tauri-apps/api/core";
import { useTranslation } from "../i18n/index.jsx";
import { useModalLayer, usePinOverlay } from "../utils/overlayStore.js";
import Icon from "./Icon.jsx";

function SnippetEditor({ snippet, folders, onSave, onCancel, onToast }) {
    const { t } = useTranslation();
    const isEdit = Boolean(snippet?.id);
    // An open editor holds unsaved text: keep the overlay from auto-hiding and
    // keep the global list shortcuts out of the way.
    useModalLayer(true);
    usePinOverlay(true);

    const [name, setName] = useState(snippet?.name || "");
    const [content, setContent] = useState(snippet?.content || "");
    const [folder, setFolder] = useState(snippet?.folder || "");
    const [newFolder, setNewFolder] = useState("");
    const [abbreviation, setAbbreviation] = useState(snippet?.abbreviation || "");
    const [detectedVars, setDetectedVars] = useState([]);

    // Escape cancels wherever focus is (the global key handler is standing down).
    useEffect(() => {
        const handler = (e) => {
            if (e.key === "Escape" && !e.defaultPrevented) {
                e.preventDefault();
                onCancel();
            }
        };
        document.addEventListener("keydown", handler);
        return () => document.removeEventListener("keydown", handler);
    }, [onCancel]);

    // Auto-detect {{variables}} in content
    useEffect(() => {
        const matches = [...content.matchAll(/\{\{(\w+)\}\}/g)];
        const unique = [...new Set(matches.map((m) => m[1]))];
        setDetectedVars(unique);
    }, [content]);

    const handleSave = async () => {
        if (!name.trim() || !content.trim()) return;

        const finalFolder = newFolder.trim() || folder;
        // Preserve existing variable defaults when editing, use "" for new vars
        const existingDefaults = (() => {
            try {
                const parsed = JSON.parse(snippet?.variables || "[]");
                const map = {};
                for (const v of parsed) if (v.name) map[v.name] = v.default ?? "";
                return map;
            } catch { return {}; }
        })();
        const variables = JSON.stringify(
            detectedVars.map((v) => ({ name: v, default: existingDefaults[v] ?? "" }))
        );

        try {
            if (isEdit) {
                await invoke("update_snippet", {
                    id: snippet.id,
                    name: name.trim(),
                    content,
                    folder: finalFolder,
                    abbreviation: abbreviation.trim(),
                    variables,
                });
            } else {
                await invoke("create_snippet", {
                    name: name.trim(),
                    content,
                    folder: finalFolder,
                    abbreviation: abbreviation.trim(),
                    variables,
                });
            }
            onToast(isEdit ? t("snippets.updated") : t("snippets.created"), "success");
            onSave();
        } catch (err) {
            console.error("Save snippet failed:", err);
            onToast(t("snippets.save_failed"), "error");
        }
    };

    return (
        <form
            className="snippet-editor"
            onSubmit={(e) => {
                e.preventDefault();
                handleSave();
            }}
            onKeyDown={(e) => {
                if (e.key === "Enter" && (e.ctrlKey || e.metaKey)) {
                    e.preventDefault();
                    handleSave();
                }
            }}
        >
            <div className="snippet-editor-header">
                <button type="button" className="icon-btn" onClick={onCancel} aria-label={t("snippets.cancel")} title={t("snippets.cancel")}>
                    <Icon name="arrowLeft" />
                </button>
                <h2 className="modal-title">{isEdit ? t("snippets.edit") : t("snippets.new")}</h2>
            </div>

            <div className="snippet-editor-body scroll-area">
                <div className="field-row">
                    <label className="field">
                        <span className="field-label">{t("snippets.name")}</span>
                        <input
                            type="text"
                            className="input"
                            value={name}
                            onChange={(e) => setName(e.target.value)}
                            placeholder={t("snippets.name_placeholder")}
                            autoFocus
                        />
                    </label>
                    <label className="field field-narrow">
                        <span className="field-label">{t("snippets.abbreviation")}</span>
                        <input
                            type="text"
                            className="input"
                            value={abbreviation}
                            onChange={(e) => setAbbreviation(e.target.value)}
                            placeholder="/greet"
                        />
                    </label>
                </div>

                <div className="field">
                    <span className="field-label" id="snippet-folder-label">{t("snippets.folder")}</span>
                    <div className="field-row">
                        <select
                            className="input"
                            value={folder}
                            onChange={(e) => setFolder(e.target.value)}
                            aria-labelledby="snippet-folder-label"
                        >
                            <option value="">—</option>
                            {folders.map((f) => (
                                <option key={f} value={f}>{f}</option>
                            ))}
                        </select>
                        <input
                            type="text"
                            className="input"
                            value={newFolder}
                            onChange={(e) => setNewFolder(e.target.value)}
                            placeholder={t("snippets.new_folder")}
                            aria-label={t("snippets.new_folder")}
                        />
                    </div>
                </div>

                <label className="field field-grow">
                    <span className="field-label">{t("snippets.content")}</span>
                    <textarea
                        className="input snippet-content-input scroll-area"
                        value={content}
                        onChange={(e) => setContent(e.target.value)}
                        rows={6}
                        placeholder={"Hello {{name}},\n\nRegarding {{project}}..."}
                    />
                </label>

                {detectedVars.length > 0 && (
                    <div className="field">
                        <span className="field-label">{t("snippets.variables")}</span>
                        <div className="chip-row">
                            {detectedVars.map((v) => (
                                <span key={v} className="chip chip-tag">{`{{${v}}}`}</span>
                            ))}
                        </div>
                    </div>
                )}
            </div>

            <div className="modal-actions">
                <button type="button" className="btn" onClick={onCancel}>
                    {t("snippets.cancel")}
                </button>
                <button type="submit" className="btn btn-primary" disabled={!name.trim() || !content.trim()}>
                    {t("snippets.save")}
                </button>
            </div>
        </form>
    );
}

export default SnippetEditor;
