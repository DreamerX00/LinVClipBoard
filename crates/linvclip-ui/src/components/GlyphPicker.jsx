import { useMemo, useRef, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { useTranslation } from "../i18n/index.jsx";
import { useGridNav } from "../hooks/useGridNav.js";
import { EmptyState } from "./ListState.jsx";

const MAX_RECENT = 24;

function readRecent(key) {
    try {
        const list = JSON.parse(localStorage.getItem(key) || "[]");
        return Array.isArray(list) ? list : [];
    } catch {
        return [];
    }
}

function pushRecent(key, glyph) {
    const next = [glyph, ...readRecent(key).filter((g) => g !== glyph)].slice(0, MAX_RECENT);
    try { localStorage.setItem(key, JSON.stringify(next)); } catch {}
}

/**
 * Searchable grid of insertable glyphs, shared by the emoji and symbol tabs.
 *
 * Arrow keys move the highlighted cell and Enter inserts it while focus stays
 * in the search box (see useGridNav).
 *
 * @param {object} props
 * @param {Record<string, Array<object>>} props.data  category → items
 * @param {string} props.glyphKey      property holding the glyph ("emoji" | "symbol")
 * @param {(category: string) => string} props.categoryLabel
 * @param {(category: string|null, glyph: string) => boolean} [props.isWide]
 * @param {string} props.recentStorageKey
 * @param {string} props.recentLabel
 * @param {string} props.emptyLabel
 * @param {string} props.gridClass
 */
function GlyphPicker({
    data,
    glyphKey,
    categoryLabel,
    isWide = () => false,
    matchCategory = false,
    recentStorageKey,
    recentLabel,
    emptyLabel,
    gridClass,
    searchQuery,
    onToast,
    keysRef,
}) {
    const { t } = useTranslation();
    const scrollRef = useRef(null);
    // Recents are read once per visit: re-sorting them on every pick would
    // shift the whole grid under the pointer.
    const [recent] = useState(() => readRecent(recentStorageKey));
    const query = (searchQuery || "").toLowerCase().trim();

    useGridNav({ containerRef: scrollRef, keysRef, resetKey: query });

    const results = useMemo(() => {
        if (!query) return null;
        const found = [];
        for (const [category, items] of Object.entries(data)) {
            const categoryHit = matchCategory && category.toLowerCase().includes(query);
            for (const item of items) {
                if (categoryHit || item.name.includes(query) || item[glyphKey].toLowerCase().includes(query)) {
                    found.push({ glyph: item[glyphKey], name: item.name, wide: isWide(category, item[glyphKey]) });
                }
            }
        }
        return found;
        // `data`, `isWide` and `glyphKey` are module constants of the caller.
        // eslint-disable-next-line react-hooks/exhaustive-deps
    }, [query]);

    const handlePick = async (glyph) => {
        try {
            const result = await invoke("type_text", { text: glyph });
            pushRecent(recentStorageKey, glyph);
            onToast?.(result === "typed" ? t("clipboard.inserted") : t("clipboard.copied"), "success");
        } catch (err) {
            console.error("Failed to insert:", err);
            onToast?.(t("clipboard.copy_failed"), "error");
        }
    };

    const cell = (glyph, name, wide, key) => (
        <button
            type="button"
            key={key}
            data-cell
            tabIndex={-1}
            className={`glyph-cell${wide ? " glyph-cell-wide" : ""}`}
            onClick={() => handlePick(glyph)}
            title={name}
            aria-label={name}
        >
            {glyph}
        </button>
    );

    if (results !== null) {
        if (results.length === 0) {
            return <EmptyState icon="search" title={emptyLabel} />;
        }
        const wide = results.some((r) => r.wide);
        return (
            <div className="picker-scroll scroll-area" ref={scrollRef}>
                <div className={`glyph-grid ${gridClass}${wide ? " glyph-grid-wide" : ""}`}>
                    {results.map((r, i) => cell(r.glyph, r.name, r.wide, i))}
                </div>
            </div>
        );
    }

    return (
        <div className="picker-scroll scroll-area" ref={scrollRef}>
            {recent.length > 0 && (
                <section className="picker-section">
                    <h3 className="section-label picker-category-header">{recentLabel}</h3>
                    <div className={`glyph-grid ${gridClass}${recent.some((g) => isWide(null, g)) ? " glyph-grid-wide" : ""}`}>
                        {recent.map((glyph, i) => cell(glyph, glyph, isWide(null, glyph), "r" + i))}
                    </div>
                </section>
            )}

            {Object.entries(data).map(([category, items]) => {
                const wide = items.length > 0 && isWide(category, items[0][glyphKey]);
                return (
                    <section key={category} className="picker-section">
                        <h3 className="section-label picker-category-header">{categoryLabel(category)}</h3>
                        <div className={`glyph-grid ${gridClass}${wide ? " glyph-grid-wide" : ""}`}>
                            {items.map((item, i) => cell(item[glyphKey], item.name, wide, i))}
                        </div>
                    </section>
                );
            })}
        </div>
    );
}

export default GlyphPicker;
