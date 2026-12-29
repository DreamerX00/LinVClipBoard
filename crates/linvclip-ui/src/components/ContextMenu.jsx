import { useState, useEffect, useLayoutEffect, useRef, useMemo } from "react";
import { invoke } from "@tauri-apps/api/core";
import { useTranslation } from "../i18n/index.jsx";
import { parseTags } from "../utils/items.js";
import { useModalLayer } from "../utils/overlayStore.js";
import Icon from "./Icon.jsx";

const EDGE_PAD = 6;

/**
 * Context menu for clipboard items.
 * Shows quick actions: copy, pin, delete, transforms, encode/decode, JSON, QR, tags.
 *
 * Sub-menus expand in place (accordion) instead of flying out to the side, so
 * the menu always fits inside the narrow overlay window. Fully keyboard
 * operable: arrows move, Right/Enter expands, Left collapses, Escape closes.
 */
function ContextMenu({ item, x, y, onClose, onPin, onDelete, onPaste, onToast, onShowQr, onItemUpdate, onSaveAsSnippet }) {
    const { t } = useTranslation();
    const menuRef = useRef(null);
    const [openSub, setOpenSub] = useState(null);
    const [tagInput, setTagInput] = useState("");
    const [showTagInput, setShowTagInput] = useState(false);
    const [ocrLoading, setOcrLoading] = useState(false);
    const tagInputRef = useRef(null);
    const [pos, setPos] = useState({ x, y, ready: false });
    useModalLayer(true);

    // Clamp into the viewport, again whenever the menu's size changes.
    useLayoutEffect(() => {
        const menu = menuRef.current;
        if (!menu) return;
        const rect = menu.getBoundingClientRect();
        const nx = Math.max(EDGE_PAD, Math.min(x, window.innerWidth - rect.width - EDGE_PAD));
        const ny = Math.max(EDGE_PAD, Math.min(y, window.innerHeight - rect.height - EDGE_PAD));
        setPos((p) => (p.x === nx && p.y === ny && p.ready ? p : { x: nx, y: ny, ready: true }));
    }, [x, y, openSub, showTagInput]);

    const menuItems = () => [...(menuRef.current?.querySelectorAll(".ctx-item:not([disabled])") ?? [])];

    useEffect(() => {
        menuItems()[0]?.focus({ preventScroll: true });
    }, []);

    // Close on outside click, Escape, outside scroll, window blur
    useEffect(() => {
        const outside = (e) => menuRef.current && !menuRef.current.contains(e.target);
        const handleMouseDown = (e) => { if (outside(e)) onClose(); };
        const handleScroll = (e) => { if (outside(e)) onClose(); };
        const handleKey = (e) => {
            const inTagInput = document.activeElement === tagInputRef.current;
            if (e.key === "Escape") {
                e.preventDefault();
                e.stopPropagation();
                if (inTagInput) {
                    setShowTagInput(false);
                    setTagInput("");
                } else {
                    onClose();
                }
                return;
            }
            if (e.key === "Tab") {
                e.preventDefault();
                onClose();
                return;
            }
            if (inTagInput) return;
            const items = menuItems();
            const idx = items.indexOf(document.activeElement);
            const focusAt = (i) => items[(i + items.length) % items.length]?.focus();
            if (e.key === "ArrowDown") { e.preventDefault(); focusAt(idx + 1); }
            else if (e.key === "ArrowUp") { e.preventDefault(); focusAt(idx < 0 ? -1 : idx - 1); }
            else if (e.key === "Home") { e.preventDefault(); focusAt(0); }
            else if (e.key === "End") { e.preventDefault(); focusAt(-1); }
            else if (e.key === "ArrowRight") {
                const sub = document.activeElement?.dataset?.sub;
                if (sub) { e.preventDefault(); setOpenSub(sub); }
            } else if (e.key === "ArrowLeft") {
                const group = document.activeElement?.closest?.(".ctx-group");
                if (group) {
                    e.preventDefault();
                    setOpenSub(null);
                    group.querySelector(".ctx-has-sub")?.focus();
                }
            }
        };

        document.addEventListener("mousedown", handleMouseDown);
        document.addEventListener("keydown", handleKey, true);
        window.addEventListener("scroll", handleScroll, true);
        window.addEventListener("blur", onClose);
        return () => {
            document.removeEventListener("mousedown", handleMouseDown);
            document.removeEventListener("keydown", handleKey, true);
            window.removeEventListener("scroll", handleScroll, true);
            window.removeEventListener("blur", onClose);
        };
    }, [onClose]);

    // Focus tag input when shown
    useEffect(() => {
        if (showTagInput && tagInputRef.current) tagInputRef.current.focus();
    }, [showTagInput]);

    const isText = item.content_type !== "image";
    const isImage = item.content_type === "image";
    const text = item.preview_text || item.content || "";
    const tags = parseTags(item);

    const formats = useMemo(() => {
        const trimmed = text.trim();
        let json = false;
        if (/^[[{"]/.test(trimmed)) {
            try { JSON.parse(trimmed); json = true; } catch {}
        }
        return {
            json,
            yaml: !json && /^[\w-]+:\s|^---\s/.test(trimmed),
            toml: !json && /^\[[\w.]+]|^\w+\s*=/.test(trimmed),
        };
    }, [text]);

    // ─── Action helpers ───

    const copyTransformed = async (result, label) => {
        try {
            await invoke("paste_raw_text", { text: result });
            onToast(`${t("toast.copied_as")} ${label}`, "success");
        } catch {
            onToast(t("clipboard.copy_failed"), "error");
        }
        onClose();
    };

    const handleCopy = () => { onPaste(item.id); onClose(); };
    const handlePin = () => { onPin(item.id); onClose(); };
    const handleDelete = () => { onDelete(item.id); onClose(); };

    // Transforms
    const handleUppercase = () => copyTransformed(text.toUpperCase(), "UPPERCASE");
    const handleLowercase = () => copyTransformed(text.toLowerCase(), "lowercase");
    const handleTitleCase = () => {
        const result = text.replace(/\w\S*/g, (w) => w[0].toUpperCase() + w.slice(1).toLowerCase());
        copyTransformed(result, "Title Case");
    };
    const handleTrim = () => copyTransformed(text.trim().replace(/\s+/g, " "), "Trimmed");

    // Encode/Decode
    const handleBase64Encode = () => {
        try {
            const result = btoa(unescape(encodeURIComponent(text)));
            copyTransformed(result, "Base64");
        } catch { onToast(t("toast.encode_failed"), "error"); onClose(); }
    };
    const handleBase64Decode = () => {
        try {
            const result = decodeURIComponent(escape(atob(text)));
            copyTransformed(result, "Base64 Decoded");
        } catch { onToast(t("toast.invalid_base64"), "error"); onClose(); }
    };
    const handleUrlEncode = () => copyTransformed(encodeURIComponent(text), "URL Encoded");
    const handleUrlDecode = () => {
        try {
            copyTransformed(decodeURIComponent(text), "URL Decoded");
        } catch { onToast(t("toast.decode_failed"), "error"); onClose(); }
    };

    // JSON
    const handleJsonPrettify = () => {
        try {
            const result = JSON.stringify(JSON.parse(text), null, 2);
            copyTransformed(result, "JSON Prettified");
        } catch { onToast(t("toast.invalid_json"), "error"); onClose(); }
    };
    const handleJsonMinify = () => {
        try {
            const result = JSON.stringify(JSON.parse(text));
            copyTransformed(result, "JSON Minified");
        } catch { onToast(t("toast.invalid_json"), "error"); onClose(); }
    };

    // Word count
    const handleWordCount = () => {
        const count = text.trim() ? text.trim().split(/\s+/).length : 0;
        const chars = text.length;
        onToast(`${t("toast.word_count")}: ${count} ${t("preview.words")}, ${chars} ${t("preview.chars")}`, "info");
        onClose();
    };

    // Format converters
    const handleJsonToYaml = () => copyTransformedFromInvoke("convert_json_to_yaml", { jsonText: text }, "YAML");
    const handleYamlToJson = () => copyTransformedFromInvoke("convert_yaml_to_json", { yamlText: text }, "JSON");
    const handleJsonToToml = () => copyTransformedFromInvoke("convert_json_to_toml", { jsonText: text }, "TOML");
    const handleTomlToJson = () => copyTransformedFromInvoke("convert_toml_to_json", { tomlText: text }, "JSON");

    const copyTransformedFromInvoke = async (cmd, args, label) => {
        try {
            const result = await invoke(cmd, args);
            await invoke("paste_raw_text", { text: result });
            onToast(`${t("toast.copied_as")} ${label}`, "success");
        } catch (err) {
            onToast(String(err), "error");
        }
        onClose();
    };

    // OCR
    const handleOcr = async () => {
        setOcrLoading(true);
        try {
            const text = await invoke("extract_text_from_image", { imagePath: item.content });
            const updated = await invoke("update_preview_text", { id: item.id, previewText: text });
            if (updated && onItemUpdate) onItemUpdate(updated);
            await invoke("paste_raw_text", { text });
            onToast(t("ocr.extracted_copied"), "success");
        } catch (err) {
            onToast(String(err), "error");
        } finally {
            setOcrLoading(false);
        }
        onClose();
    };

    // QR Code
    const handleQrCode = () => {
        onShowQr(text);
        onClose();
    };

    // Tags
    const handleAddTag = async () => {
        const tag = tagInput.trim();
        if (!tag) return;
        try {
            const updated = await invoke("add_tag", { id: item.id, tag });
            if (updated && onItemUpdate) onItemUpdate(updated);
            onToast(t("toast.tag_added").replace("{tag}", tag), "success");
        } catch (e) {
            onToast(String(e), "error");
        }
        setTagInput("");
        setShowTagInput(false);
        onClose();
    };

    const handleRemoveTag = async (tag) => {
        try {
            const updated = await invoke("remove_tag", { id: item.id, tag });
            if (updated && onItemUpdate) onItemUpdate(updated);
            onToast(t("toast.tag_removed").replace("{tag}", tag), "success");
        } catch (e) {
            onToast(String(e), "error");
        }
        onClose();
    };

    const sub = (id, icon, label, children) => (
        <div className={`ctx-group${openSub === id ? " open" : ""}`}>
            <button
                type="button"
                className="ctx-item ctx-has-sub"
                role="menuitem"
                aria-haspopup="true"
                aria-expanded={openSub === id}
                data-sub={id}
                onClick={() => setOpenSub(openSub === id ? null : id)}
            >
                <Icon name={icon} className="ctx-icon" />
                <span className="ctx-label">{label}</span>
                <Icon name="chevronRight" className="ctx-arrow" />
            </button>
            {openSub === id && <div className="ctx-submenu" role="menu">{children}</div>}
        </div>
    );

    const entry = (icon, label, onClick, extra = {}) => (
        <button type="button" className={`ctx-item${extra.danger ? " ctx-danger" : ""}`} role="menuitem" onClick={onClick} disabled={extra.disabled}>
            {icon && <Icon name={icon} className="ctx-icon" />}
            <span className="ctx-label">{label}</span>
        </button>
    );

    return (
        <div
            className="context-menu scroll-area"
            ref={menuRef}
            // Transparent (not hidden) until placed, so its first item can take focus.
            style={{ left: pos.x, top: pos.y, opacity: pos.ready ? 1 : 0 }}
            role="menu"
            aria-label={t("keybind.context_menu")}
            onContextMenu={(e) => e.preventDefault()}
        >
            {entry("copy", t("context.copy"), handleCopy)}
            {entry(item.pinned ? "pinOff" : "pin", item.pinned ? t("context.unpin") : t("context.pin"), handlePin)}
            {entry("trash", t("context.delete"), handleDelete, { danger: true })}

            <div className="ctx-separator" role="separator" />

            {isText && sub("transform", "transform", t("context.transform"), (
                <>
                    {entry(null, "UPPERCASE", handleUppercase)}
                    {entry(null, "lowercase", handleLowercase)}
                    {entry(null, "Title Case", handleTitleCase)}
                    {entry(null, t("context.trim"), handleTrim)}
                </>
            ))}

            {isText && sub("encode", "key", t("context.encode_decode"), (
                <>
                    {entry(null, t("context.base64_encode"), handleBase64Encode)}
                    {entry(null, t("context.base64_decode"), handleBase64Decode)}
                    {entry(null, t("context.url_encode"), handleUrlEncode)}
                    {entry(null, t("context.url_decode"), handleUrlDecode)}
                </>
            ))}

            {isText && sub("json", "braces", t("context.json"), (
                <>
                    {entry(null, t("context.json_prettify"), handleJsonPrettify)}
                    {entry(null, t("context.json_minify"), handleJsonMinify)}
                </>
            ))}

            {isText && (formats.json || formats.yaml || formats.toml) && sub("convert", "refresh", t("context.convert"), (
                <>
                    {formats.json && entry(null, "JSON → YAML", handleJsonToYaml)}
                    {formats.json && entry(null, "JSON → TOML", handleJsonToToml)}
                    {formats.yaml && entry(null, "YAML → JSON", handleYamlToJson)}
                    {formats.toml && entry(null, "TOML → JSON", handleTomlToJson)}
                </>
            ))}

            {isImage && entry("scan", ocrLoading ? t("ocr.extracting") : t("context.ocr"), handleOcr, { disabled: ocrLoading })}

            <div className="ctx-separator" role="separator" />

            {isText && entry("qr", t("context.qr_code"), handleQrCode)}
            {isText && onSaveAsSnippet && entry("snippet", t("context.save_as_snippet"), () => { onSaveAsSnippet(item); onClose(); })}
            {isText && entry("hash", t("context.word_count"), handleWordCount)}

            {isText && <div className="ctx-separator" role="separator" />}

            {!showTagInput ? (
                entry("tag", t("context.add_tag"), () => setShowTagInput(true))
            ) : (
                <div className="ctx-tag-input-row">
                    <input
                        ref={tagInputRef}
                        className="input ctx-tag-input"
                        value={tagInput}
                        onChange={(e) => setTagInput(e.target.value)}
                        onKeyDown={(e) => {
                            if (e.key === "Enter") handleAddTag();
                        }}
                        placeholder={t("context.tag_placeholder")}
                        aria-label={t("context.add_tag")}
                        maxLength={30}
                    />
                    <button type="button" className="icon-btn" onClick={handleAddTag} aria-label={t("context.add_tag")}>
                        <Icon name="plus" />
                    </button>
                </div>
            )}

            {tags.length > 0 && sub("tags", "x", t("context.remove_tags"), (
                <>{tags.map((tg) => <span key={tg}>{entry("tag", tg, () => handleRemoveTag(tg))}</span>)}</>
            ))}
        </div>
    );
}

export default ContextMenu;
