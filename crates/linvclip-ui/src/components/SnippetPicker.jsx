import { useState, useEffect, useCallback, useRef } from "react";
import { invoke } from "@tauri-apps/api/core";
import { useTranslation } from "../i18n/index.jsx";
import { useGridNav } from "../hooks/useGridNav.js";
import SnippetEditor from "./SnippetEditor.jsx";
import SnippetVarDialog from "./SnippetVarDialog.jsx";
import { EmptyState } from "./ListState.jsx";
import Icon from "./Icon.jsx";

function SnippetPicker({ searchQuery, onToast, initialContent, onConsumeInitContent, onConfirm, keysRef }) {
    const { t } = useTranslation();
    const [snippets, setSnippets] = useState([]);
    const [folders, setFolders] = useState([]);
    const [activeFolder, setActiveFolder] = useState(null); // null = All
    const [editorOpen, setEditorOpen] = useState(false);
    const [editingSnippet, setEditingSnippet] = useState(null);
    const [varDialogSnippet, setVarDialogSnippet] = useState(null);
    const [loadError, setLoadError] = useState(null);
    const listRef = useRef(null);

    // Up/Down + Enter over the snippet rows while focus stays in the search box.
    useGridNav({
        containerRef: listRef,
        keysRef: editorOpen ? undefined : keysRef,
        resetKey: `${searchQuery || ""}|${activeFolder || ""}|${snippets.length}|${editorOpen}`,
    });

    // Auto-open editor when initialContent is provided (from "Save as Snippet")
    useEffect(() => {
        if (initialContent) {
            setEditingSnippet({ content: initialContent, name: "", folder: "", abbreviation: "", variables: "[]" });
            setEditorOpen(true);
            onConsumeInitContent?.();
        }
    }, [initialContent, onConsumeInitContent]);

    const fetchSnippets = useCallback(async () => {
        try {
            const query = (searchQuery || "").trim();
            const result = query
                ? await invoke("search_snippets", { query })
                : await invoke("list_snippets", { folder: activeFolder || null });
            setSnippets(Array.isArray(result) ? result : []);

            const all = await invoke("list_snippets", { folder: null });
            setFolders([...new Set((Array.isArray(all) ? all : []).map((s) => s.folder).filter(Boolean))].sort());
            setLoadError(null);
        } catch (err) {
            console.error("Failed to fetch snippets:", err);
            setLoadError(String(err));
        }
    }, [searchQuery, activeFolder]);

    useEffect(() => {
        fetchSnippets();
    }, [fetchSnippets]);

    const runSnippet = async (snippet, variables) => {
        try {
            await invoke("use_snippet", { id: snippet.id, variables });
            onToast(t("snippets.copied"), "success");
            setVarDialogSnippet(null);
            fetchSnippets(); // refresh use_count
        } catch (err) {
            onToast(String(err), "error");
        }
    };

    const handleUse = (snippet) => {
        if (/\{\{\w+\}\}/.test(snippet.content)) {
            setVarDialogSnippet(snippet);
        } else {
            runSnippet(snippet, {});
        }
    };

    const handleDelete = (snippet) => {
        onConfirm({
            message: t("snippets.confirm_delete").replace("{name}", snippet.name),
            onConfirm: async () => {
                try {
                    await invoke("delete_snippet", { id: snippet.id });
                    fetchSnippets();
                    onToast(t("snippets.deleted"), "success");
                } catch (err) {
                    onToast(String(err), "error");
                }
            },
        });
    };

    const closeEditor = () => {
        setEditorOpen(false);
        setEditingSnippet(null);
    };

    if (editorOpen) {
        return (
            <SnippetEditor
                snippet={editingSnippet}
                folders={folders}
                onSave={() => {
                    closeEditor();
                    fetchSnippets();
                }}
                onCancel={closeEditor}
                onToast={onToast}
            />
        );
    }

    const folderChip = (value, label) => (
        <button
            type="button"
            key={value ?? "__all"}
            role="radio"
            aria-checked={activeFolder === value}
            className={`pill${activeFolder === value ? " pill-active" : ""}`}
            onMouseDown={(e) => e.preventDefault()}
            onClick={() => setActiveFolder(value)}
            title={label}
        >
            {label}
        </button>
    );

    return (
        <div className="snippet-picker">
            {varDialogSnippet && (
                <SnippetVarDialog
                    snippet={varDialogSnippet}
                    onSubmit={(values) => runSnippet(varDialogSnippet, values)}
                    onCancel={() => setVarDialogSnippet(null)}
                />
            )}

            <div className="snippet-toolbar">
                <div className="filter-pills snippet-folders" role="radiogroup" aria-label={t("snippets.folder")}>
                    {folderChip(null, t("filters.all"))}
                    {folders.map((f) => folderChip(f, f))}
                </div>
                <button
                    type="button"
                    className="btn btn-sm btn-primary snippet-new-btn"
                    onClick={() => {
                        setEditingSnippet(null);
                        setEditorOpen(true);
                    }}
                >
                    <Icon name="plus" /> <span className="snippet-new-label">{t("snippets.new")}</span>
                </button>
            </div>

            {loadError ? (
                <EmptyState icon="alert" tone="warning" title={t("snippets.load_failed")} detail={loadError}>
                    <button type="button" className="btn" onClick={fetchSnippets}>
                        <Icon name="refresh" /> {t("daemon.retry")}
                    </button>
                </EmptyState>
            ) : snippets.length === 0 ? (
                <EmptyState
                    icon={searchQuery ? "search" : "snippet"}
                    title={searchQuery ? t("snippets.no_results") : t("snippets.no_snippets")}
                />
            ) : (
                <div className="snippet-list scroll-area" ref={listRef} role="listbox" aria-label={t("tabs.snippets")}>
                    {snippets.map((snippet) => (
                        <div key={snippet.id} className="snippet-item-wrap">
                            <button
                                type="button"
                                data-cell
                                tabIndex={-1}
                                role="option"
                                aria-selected="false"
                                className="snippet-item"
                                onClick={() => handleUse(snippet)}
                            >
                                <span className="snippet-item-header">
                                    <span className="snippet-name">{snippet.name}</span>
                                    {snippet.abbreviation && <span className="chip chip-mono">{snippet.abbreviation}</span>}
                                    {snippet.use_count > 0 && (
                                        <span className="snippet-use-count" title={`${snippet.use_count} ${t("snippets.use_count")}`}>
                                            ×{snippet.use_count}
                                        </span>
                                    )}
                                </span>
                                <span className="snippet-preview">{snippet.content.replace(/\s+/g, " ").slice(0, 160)}</span>
                            </button>
                            <div className="clip-actions">
                                <button
                                    type="button"
                                    className="icon-btn"
                                    tabIndex={-1}
                                    onClick={() => {
                                        setEditingSnippet(snippet);
                                        setEditorOpen(true);
                                    }}
                                    title={t("snippets.edit")}
                                    aria-label={t("snippets.edit")}
                                >
                                    <Icon name="edit" />
                                </button>
                                <button
                                    type="button"
                                    className="icon-btn icon-btn-danger"
                                    tabIndex={-1}
                                    onClick={() => handleDelete(snippet)}
                                    title={t("snippets.delete")}
                                    aria-label={t("snippets.delete")}
                                >
                                    <Icon name="trash" />
                                </button>
                            </div>
                        </div>
                    ))}
                </div>
            )}
        </div>
    );
}

export default SnippetPicker;
