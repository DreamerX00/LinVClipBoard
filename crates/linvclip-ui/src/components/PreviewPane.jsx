import { useState, useEffect, useMemo } from "react";
import { invoke } from "@tauri-apps/api/core";
import ReactMarkdown from "react-markdown";
import remarkGfm from "remark-gfm";
import { useTranslation } from "../i18n/index.jsx";
import LinkCard from "./LinkCard.jsx";
import Icon from "./Icon.jsx";
import { openExternal } from "../utils/openExternal.js";

/** Markdown links open in the default browser, never inside the webview. */
const MARKDOWN_COMPONENTS = {
    a: ({ href, children }) => (
        <a
            href={href}
            onClick={(e) => {
                e.preventDefault();
                openExternal(href);
            }}
        >
            {children}
        </a>
    ),
};

/**
 * Detects the content category for preview rendering.
 * Returns: "url" | "json" | "markdown" | "code" | "text" | "image"
 */
function detectContentType(item) {
    if (!item) return "text";
    if (item.content_type === "image") return "image";

    const text = (item.preview_text || item.content || "").trim();
    if (!text) return "text";

    // URL
    if (/^https?:\/\/\S+$/i.test(text)) return "url";

    // JSON
    if ((text.startsWith("{") || text.startsWith("[")) && text.length > 2) {
        try { JSON.parse(text); return "json"; } catch {}
    }

    // Markdown heuristics: headers, bold, links, code blocks, lists
    const mdScore =
        (/^#{1,6}\s/m.test(text) ? 1 : 0) +
        (/\*\*.+\*\*/m.test(text) ? 1 : 0) +
        (/\[.+\]\(.+\)/m.test(text) ? 1 : 0) +
        (/^```/m.test(text) ? 1 : 0) +
        (/^[-*]\s/m.test(text) ? 1 : 0);
    if (mdScore >= 2) return "markdown";

    // Code heuristics
    const codePatterns = /[{};=>]|function |const |let |var |import |def |class |<\/?\w+>/;
    if (codePatterns.test(text) && text.split("\n").length > 2) return "code";

    return "text";
}

function PreviewPane({ item, onPaste, onToast, onItemUpdate }) {
    const { t } = useTranslation();
    const [highlightedHtml, setHighlightedHtml] = useState("");
    const [imgSrc, setImgSrc] = useState(null);
    const [detectedLang, setDetectedLang] = useState("");
    const [ocrText, setOcrText] = useState("");
    const [ocrLoading, setOcrLoading] = useState(false);

    const contentType = useMemo(() => detectContentType(item), [item]);
    const text = item ? (item.preview_text || item.content || "") : "";

    // Stats
    const lineCount = text ? text.split("\n").length : 0;
    const wordCount = text.trim() ? text.trim().split(/\s+/).length : 0;

    // Fetch syntax highlighting for code / JSON
    useEffect(() => {
        if (!item) return;
        let cancelled = false;
        setHighlightedHtml("");
        setDetectedLang("");

        if (contentType === "code" || contentType === "json") {
            const lang = contentType === "json" ? "json" : undefined;

            // Detect language first
            invoke("detect_language", { code: text })
                .then((lang) => { if (!cancelled) setDetectedLang(lang); })
                .catch(() => {});

            invoke("highlight_code", { code: text, language: lang })
                .then((html) => { if (!cancelled) setHighlightedHtml(html); })
                .catch(() => {});
        }

        return () => { cancelled = true; };
        // Keyed by item id; `text` is derived from the item.
        // eslint-disable-next-line react-hooks/exhaustive-deps
    }, [item?.id, contentType]);

    // Reset OCR text on item change
    useEffect(() => {
        setOcrText("");
        setOcrLoading(false);
    }, [item?.id]);

    // Full-size image — only here; the list asks for thumbnails.
    const imagePath = item?.content_type === "image" ? item.content : null;
    useEffect(() => {
        setImgSrc(null);
        if (!imagePath) return undefined;
        let cancelled = false;
        invoke("get_image_base64", { path: imagePath })
            .then((src) => { if (!cancelled) setImgSrc(src); })
            .catch(() => { if (!cancelled) setImgSrc(null); });
        return () => { cancelled = true; };
    }, [imagePath]);

    const handleOcr = async () => {
        if (!item || item.content_type !== "image" || ocrLoading) return;
        setOcrLoading(true);
        try {
            const extracted = await invoke("extract_text_from_image", { imagePath: item.content });
            setOcrText(extracted);
            // Update preview text so it's searchable via FTS
            const updated = await invoke("update_preview_text", { id: item.id, previewText: extracted });
            if (updated) onItemUpdate?.(updated);
            onToast?.(t("ocr.extracted"), "success");
        } catch (err) {
            onToast?.(String(err), "error");
        } finally {
            setOcrLoading(false);
        }
    };

    const handleCopyOcrText = async () => {
        try {
            await invoke("paste_raw_text", { text: ocrText });
            onToast?.(t("clipboard.copied"), "success");
        } catch {
            onToast?.(t("clipboard.copy_failed"), "error");
        }
    };

    if (!item) {
        return (
            <aside className="preview-pane preview-empty" aria-label={t("preview.title")}>
                <Icon name="panel" className="preview-empty-icon" />
                <p>{t("preview.no_selection")}</p>
            </aside>
        );
    }

    return (
        <aside className="preview-pane" aria-label={t("preview.title")}>
            <div className="preview-header">
                <div className="preview-stats">
                    {detectedLang && contentType === "code" && <span className="badge badge-accent">{detectedLang}</span>}
                    {contentType === "json" && <span className="badge badge-accent">JSON</span>}
                    {contentType !== "image" ? (
                        <span className="preview-meta">
                            {lineCount} {t("preview.lines")} · {wordCount} {t("preview.words")} · {text.length} {t("preview.chars")}
                        </span>
                    ) : (
                        <span className="preview-meta">{item.preview_text}</span>
                    )}
                </div>
                <div className="preview-actions">
                    {contentType === "url" && (
                        <button
                            type="button"
                            className="icon-btn"
                            onClick={() => openExternal(text)}
                            title={t("preview.open_external")}
                            aria-label={t("preview.open_external")}
                        >
                            <Icon name="external" />
                        </button>
                    )}
                    <button type="button" className="btn btn-sm btn-primary" onClick={() => onPaste(item.id)}>
                        <Icon name="copy" /> {t("preview.copy")}
                    </button>
                </div>
            </div>

            <div className="preview-content scroll-area">
                {contentType === "image" && (
                    <div className="preview-image">
                        {imgSrc ? (
                            <img src={imgSrc} alt={t("clipboard.image_preview")} />
                        ) : (
                            <div className="preview-image-placeholder"><div className="spinner" /></div>
                        )}
                        <div className="preview-ocr-section">
                            <button type="button" className="btn btn-sm" onClick={handleOcr} disabled={ocrLoading}>
                                <Icon name={ocrLoading ? "spinner" : "scan"} className={ocrLoading ? "spin" : ""} />
                                {ocrLoading ? t("ocr.extracting") : t("ocr.extract")}
                            </button>
                            {ocrText && (
                                <div className="preview-ocr-result">
                                    <div className="preview-ocr-header">
                                        <span className="section-label">{t("ocr.extracted")}</span>
                                        <button type="button" className="btn btn-sm" onClick={handleCopyOcrText}>
                                            <Icon name="copy" /> {t("ocr.copy_text")}
                                        </button>
                                    </div>
                                    <pre className="preview-pre">{ocrText}</pre>
                                </div>
                            )}
                        </div>
                    </div>
                )}

                {contentType === "url" && <LinkCard url={text} />}

                {contentType === "markdown" && (
                    <div className="preview-markdown">
                        <ReactMarkdown remarkPlugins={[remarkGfm]} components={MARKDOWN_COMPONENTS}>{text}</ReactMarkdown>
                    </div>
                )}

                {(contentType === "code" || contentType === "json") && (
                    <div className="preview-code">
                        {highlightedHtml ? (
                            <div dangerouslySetInnerHTML={{ __html: highlightedHtml }} />
                        ) : (
                            <pre className="sh-code">{text}</pre>
                        )}
                    </div>
                )}

                {contentType === "text" && <pre className="preview-pre">{text}</pre>}
            </div>
        </aside>
    );
}

export default PreviewPane;
