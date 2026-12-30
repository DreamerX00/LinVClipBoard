import { useState, useMemo } from "react";
import { useTranslation } from "../i18n/index.jsx";
import Modal from "./Modal.jsx";

function SnippetVarDialog({ snippet, onSubmit, onCancel }) {
    const { t } = useTranslation();

    // Extract variable names from content
    const varNames = useMemo(() => {
        const matches = [...snippet.content.matchAll(/\{\{(\w+)\}\}/g)];
        return [...new Set(matches.map((m) => m[1]))];
    }, [snippet.content]);

    // Parse defaults from snippet.variables JSON
    const defaults = useMemo(() => {
        try {
            const parsed = JSON.parse(snippet.variables || "[]");
            const map = {};
            for (const v of parsed) {
                if (v.name) map[v.name] = v.default ?? "";
            }
            return map;
        } catch {
            return {};
        }
    }, [snippet.variables]);

    const [values, setValues] = useState(() => {
        const init = {};
        for (const name of varNames) init[name] = defaults[name] || "";
        return init;
    });

    // Live preview
    const preview = useMemo(() => {
        let result = snippet.content;
        for (const [key, val] of Object.entries(values)) {
            result = result.replaceAll(`{{${key}}}`, val || `{{${key}}}`);
        }
        return result;
    }, [snippet.content, values]);

    return (
        <Modal className="var-dialog" label={t("snippets.fill_variables")} onClose={onCancel}>
            <div className="modal-header" data-tauri-drag-region>
                <h2 className="modal-title" data-tauri-drag-region>{t("snippets.fill_variables")}</h2>
            </div>
            <form
                className="var-dialog-body scroll-area"
                onSubmit={(e) => {
                    e.preventDefault();
                    onSubmit(values);
                }}
            >
                {varNames.map((name, i) => (
                    <label key={name} className="field">
                        <span className="field-label">{name}</span>
                        <input
                            type="text"
                            className="input"
                            value={values[name] || ""}
                            onChange={(e) => setValues((prev) => ({ ...prev, [name]: e.target.value }))}
                            data-autofocus={i === 0 ? "" : undefined}
                        />
                    </label>
                ))}
                <div className="field">
                    <span className="field-label">{t("snippets.preview")}</span>
                    <pre className="var-preview scroll-area">{preview}</pre>
                </div>
                <div className="modal-actions">
                    <button type="button" className="btn" onClick={onCancel}>{t("snippets.cancel")}</button>
                    <button type="submit" className="btn btn-primary">{t("snippets.copy")}</button>
                </div>
            </form>
        </Modal>
    );
}

export default SnippetVarDialog;
