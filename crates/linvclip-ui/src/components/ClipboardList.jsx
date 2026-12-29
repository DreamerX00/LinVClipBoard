import { memo, useEffect, useMemo, useRef, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { useTranslation } from "../i18n/index.jsx";
import { detectSmartContent, hasSensitiveContent, redactText } from "../utils/smartDetect.js";
import { formatRelativeTime, formatFullTime, dateGroup } from "../utils/time.js";
import { parseTags } from "../utils/items.js";
import { getCachedThumbnail, loadThumbnail } from "../utils/thumbnails.js";
import { openExternal } from "../utils/openExternal.js";
import Icon from "./Icon.jsx";

const TYPE_ICONS = {
    plain_text: "text",
    html: "globe",
    image: "image",
    rich_text: "snippet",
    files: "folder",
    uri: "link",
};

const PREVIEW_CHARS = 240;

/** Collapse whitespace so a multi-line clip reads as one flowing preview. */
function formatPreview(text, maxLen = PREVIEW_CHARS) {
    if (!text) return "";
    const clean = text.replace(/\s*\n\s*/g, " ↵ ").replace(/\s+/g, " ").trim();
    return clean.length > maxLen ? clean.slice(0, maxLen - 1) + "…" : clean;
}

/** Heuristic: content looks like code if it has braces, semicolons, arrows, etc. */
function looksLikeCode(text) {
    if (!text) return false;
    return /[{};]|=>|function |const |let |var |import |def |class |<\/?\w+>/.test(text);
}

function fileNames(item) {
    try {
        const files = JSON.parse(item.content);
        if (!Array.isArray(files)) return null;
        return files.map((f) => String(f).split(/[\\/]/).pop() || String(f));
    } catch {
        return null;
    }
}

function extractDomain(content) {
    return (content || "").replace(/^[a-z]+:\/\//i, "").split(/[/?#]/)[0] || content;
}

/** Thumbnail for an image item: cached by id, requested at list size only. */
function useThumbnail(item) {
    const isImage = item.content_type === "image";
    const [src, setSrc] = useState(() => (isImage ? getCachedThumbnail(item.id) : null));

    useEffect(() => {
        if (!isImage) return undefined;
        const cached = getCachedThumbnail(item.id);
        if (cached) {
            setSrc(cached);
            return undefined;
        }
        let cancelled = false;
        loadThumbnail(item)
            .then((data) => { if (!cancelled) setSrc(data); })
            .catch(() => {});
        return () => { cancelled = true; };
        // Keyed by id: the periodic refresh must not trigger a new request.
        // eslint-disable-next-line react-hooks/exhaustive-deps
    }, [item.id, isImage]);

    return src;
}

const ClipItem = memo(function ClipItem({
    item,
    index,
    isSelected,
    isChecked,
    isMultiSelect,
    timeLabel,
    smartPaste,
    redact,
    onPaste,
    onPin,
    onDelete,
    onContextMenu,
    onSelectToggle,
    onSelectRange,
    onToast,
    onItemUpdate,
}) {
    const { t, lang } = useTranslation();
    const thumb = useThumbnail(item);
    const [ocrLoading, setOcrLoading] = useState(false);

    const isImage = item.content_type === "image";
    const text = item.preview_text || item.content || "";
    const tags = useMemo(() => parseTags(item), [item]);

    const smartChips = useMemo(
        () => (smartPaste && !isImage ? detectSmartContent(text) : []),
        [smartPaste, isImage, text]
    );
    const isSensitive = useMemo(
        () => Boolean(redact) && !isImage && hasSensitiveContent(text),
        [redact, isImage, text]
    );

    const handleOcr = async (e) => {
        e.stopPropagation();
        if (ocrLoading) return;
        setOcrLoading(true);
        try {
            const extracted = await invoke("extract_text_from_image", { imagePath: item.content });
            // Save OCR text as preview_text so it's searchable
            const updated = await invoke("update_preview_text", { id: item.id, previewText: extracted });
            if (updated) onItemUpdate?.(updated);
            await invoke("paste_raw_text", { text: extracted });
            onToast?.(t("ocr.extracted_copied"), "success");
        } catch (err) {
            onToast?.(String(err), "error");
        } finally {
            setOcrLoading(false);
        }
    };

    const handleChipClick = async (e, chip) => {
        e.stopPropagation();
        const { action } = chip;
        if (action.type === "mailto" || action.type === "open") {
            if (!(await openExternal(action.url))) onToast?.(t("toast.open_failed"), "error");
        } else if (action.value) {
            try {
                await invoke("paste_raw_text", { text: action.value });
                onToast?.(`${t("clipboard.copied")} ${action.value}`, "success");
            } catch {
                onToast?.(t("clipboard.copy_failed"), "error");
            }
        }
    };

    const handleClick = (e) => {
        if (e.ctrlKey || e.metaKey) {
            e.preventDefault();
            onSelectToggle?.(item.id);
        } else if (e.shiftKey) {
            e.preventDefault();
            onSelectRange?.(index);
        } else if (isMultiSelect) {
            onSelectToggle?.(item.id);
        } else {
            onPaste(item.id);
        }
    };

    let body;
    if (isImage) {
        body = (
            <div className="clip-image">
                <span className="clip-thumb">
                    {thumb ? (
                        <img src={thumb} alt={t("clipboard.image_preview")} draggable="false" />
                    ) : (
                        <Icon name="image" />
                    )}
                </span>
                <span className="clip-image-info">
                    <span className="clip-image-dims">{item.preview_text || t("clipboard.image_preview")}</span>
                    <button
                        type="button"
                        className="chip chip-action"
                        onClick={handleOcr}
                        disabled={ocrLoading}
                        title={t("ocr.extract")}
                        tabIndex={-1}
                    >
                        <Icon name={ocrLoading ? "spinner" : "scan"} className={ocrLoading ? "spin" : ""} />
                        {t("ocr.button_label")}
                    </button>
                </span>
            </div>
        );
    } else if (item.content_type === "files") {
        const names = fileNames(item);
        body = (
            <p className="clip-text">
                {names
                    ? names.slice(0, 3).join(", ") + (names.length > 3 ? ` +${names.length - 3}` : "")
                    : formatPreview(item.preview_text)}
            </p>
        );
    } else if (item.content_type === "uri") {
        body = (
            <p className="clip-text clip-text-uri">
                <span className="clip-domain">{extractDomain(item.content)}</span>
                <span className="clip-url-rest">{(item.content || "").replace(/^[a-z]+:\/\/[^/?#]*/i, "")}</span>
            </p>
        );
    } else {
        const isCode = !isSensitive && looksLikeCode(text);
        body = (
            <p className={`clip-text${isCode ? " clip-text-code" : ""}${isSensitive ? " clip-text-sensitive" : ""}`}>
                {isSensitive ? redactText(text, PREVIEW_CHARS) : formatPreview(text)}
            </p>
        );
    }

    const hasMeta = isSensitive || tags.length > 0 || smartChips.length > 0;

    return (
        <div
            className={`clip-item${isSelected ? " selected" : ""}${item.pinned ? " pinned" : ""}${isChecked ? " checked" : ""}`}
            data-index={index}
            onClick={handleClick}
            onContextMenu={(e) => {
                e.preventDefault();
                e.stopPropagation();
                onContextMenu?.(e, item);
            }}
            role="option"
            aria-selected={isSelected}
            aria-label={`${t("types." + (TYPE_ICONS[item.content_type] ? item.content_type : "plain_text"))}: ${formatPreview(isSensitive ? redactText(text, 60) : text, 60)}`}
        >
            {isMultiSelect || isChecked ? (
                <span
                    className={`clip-check${isChecked ? " clip-check-on" : ""}`}
                    role="checkbox"
                    aria-checked={isChecked}
                    onClick={(e) => { e.stopPropagation(); onSelectToggle?.(item.id); }}
                >
                    {isChecked && <Icon name="check" />}
                </span>
            ) : (
                <span className={`clip-type clip-type-${item.content_type}`}>
                    <Icon name={TYPE_ICONS[item.content_type] || "clipboard"} />
                </span>
            )}

            <div className="clip-main">
                {body}
                {hasMeta && (
                    <div className="clip-meta">
                        {isSensitive && (
                            <span className="chip chip-warning" title={t("security.sensitive_detected")}>
                                <Icon name="lock" /> {t("security.sensitive_short")}
                            </span>
                        )}
                        {tags.map((tg) => (
                            <span key={tg} className="chip chip-tag"><Icon name="tag" />{tg}</span>
                        ))}
                        {smartChips.map((chip) => (
                            <button
                                type="button"
                                key={chip.type}
                                className="chip chip-action"
                                onClick={(e) => handleChipClick(e, chip)}
                                title={chip.match}
                                tabIndex={-1}
                            >
                                {chip.type === "color" ? (
                                    <span className="chip-swatch" style={{ background: chip.match }} />
                                ) : (
                                    <Icon name={chip.icon} />
                                )}
                                {t("smart." + chip.type)}
                            </button>
                        ))}
                    </div>
                )}
            </div>

            <div className="clip-side">
                <span className="clip-time" title={formatFullTime(item.created_at, lang)}>
                    {item.pinned && <Icon name="pin" className="clip-pin-mark" />}
                    {timeLabel}
                </span>
            </div>

            {/* Overlaid on the right edge, so showing them never moves the row. */}
            <div className="clip-actions">
                <button
                    type="button"
                    className="icon-btn"
                    onClick={(e) => { e.stopPropagation(); onPin(item.id); }}
                    title={item.pinned ? t("clipboard.unpin") : t("clipboard.pin")}
                    aria-label={item.pinned ? t("clipboard.unpin") : t("clipboard.pin")}
                    tabIndex={-1}
                >
                    <Icon name={item.pinned ? "pinOff" : "pin"} />
                </button>
                <button
                    type="button"
                    className="icon-btn icon-btn-danger"
                    onClick={(e) => { e.stopPropagation(); onDelete(item.id); }}
                    title={t("clipboard.delete")}
                    aria-label={t("clipboard.delete")}
                    tabIndex={-1}
                >
                    <Icon name="trash" />
                </button>
            </div>
        </div>
    );
});

function ClipboardList({
    items,
    selectedIndex,
    now,
    onPaste,
    onPin,
    onDelete,
    onLoadMore,
    loadingMore,
    hasMore,
    onContextMenu,
    selectedIds,
    onSelectToggle,
    onSelectRange,
    smartPaste,
    redact,
    onToast,
    onItemUpdate,
    listRef,
}) {
    const { t, lang } = useTranslation();
    const ownRef = useRef(null);
    const ref = listRef || ownRef;

    // Keep the keyboard selection visible. Index 0 scrolls fully to the top so
    // the first group header is shown too.
    useEffect(() => {
        const list = ref.current;
        if (!list) return;
        if (selectedIndex <= 0) {
            list.scrollTop = 0;
            return;
        }
        list.querySelector(`[data-index="${selectedIndex}"]`)?.scrollIntoView?.({ block: "nearest" });
    }, [selectedIndex, ref]);

    const handleScroll = () => {
        const list = ref.current;
        if (!list || loadingMore || !hasMore) return;
        if (list.scrollHeight - list.scrollTop - list.clientHeight < 160) onLoadMore();
    };

    const isMultiSelect = Boolean(selectedIds && selectedIds.size > 0);

    const groupLabel = (group) => {
        if (group.kind === "pinned") return t("filters.pinned");
        if (group.kind === "today") return t("time.today");
        if (group.kind === "yesterday") return t("time.yesterday");
        return group.label;
    };

    let lastGroup = null;

    return (
        <div
            className="clipboard-list scroll-area"
            ref={ref}
            onScroll={handleScroll}
            role="listbox"
            aria-label={t("tabs.clipboard")}
            aria-multiselectable={isMultiSelect || undefined}
        >
            {items.map((item, index) => {
                const group = dateGroup(item, now, lang);
                const header = group.key !== lastGroup ? groupLabel(group) : null;
                lastGroup = group.key;
                const time = formatRelativeTime(item.created_at, now, lang, { underDayHeader: !item.pinned });
                return (
                    <FragmentWithHeader key={item.id} header={header}>
                        <ClipItem
                            item={item}
                            index={index}
                            isSelected={index === selectedIndex}
                            isChecked={selectedIds ? selectedIds.has(item.id) : false}
                            isMultiSelect={isMultiSelect}
                            timeLabel={time === "now" ? t("time.now") : time}
                            smartPaste={smartPaste}
                            redact={redact}
                            onPaste={onPaste}
                            onPin={onPin}
                            onDelete={onDelete}
                            onContextMenu={onContextMenu}
                            onSelectToggle={onSelectToggle}
                            onSelectRange={onSelectRange}
                            onToast={onToast}
                            onItemUpdate={onItemUpdate}
                        />
                    </FragmentWithHeader>
                );
            })}

            {hasMore && (
                <button type="button" className="list-more" onClick={onLoadMore} disabled={loadingMore} tabIndex={-1}>
                    {loadingMore ? <span className="spinner spinner-sm" role="status" aria-label={t("common.loading")} /> : t("clipboard.load_more")}
                </button>
            )}
        </div>
    );
}

function FragmentWithHeader({ header, children }) {
    return (
        <>
            {header && <div className="list-group-label" role="presentation">{header}</div>}
            {children}
        </>
    );
}

export default ClipboardList;
