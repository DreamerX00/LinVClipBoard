import { useTranslation } from "../i18n/index.jsx";
import symbolData from "../data/symbols.json";
import GlyphPicker from "./GlyphPicker.jsx";

/** i18n keys for the symbol categories; kaomoji categories use their name directly */
const CATEGORY_KEYS = {
    "Math": "symbol.math",
    "Arrows": "symbol.arrows",
    "Currency": "symbol.currency",
    "Greek": "symbol.greek",
    "Superscript & Subscript": "symbol.superscript",
    "Punctuation": "symbol.punctuation",
    "Box Drawing": "symbol.box_drawing",
};

/** Kaomoji (multi-character) entries need wider cells than single symbols. */
const isWide = (category, glyph) => (category ? !(category in CATEGORY_KEYS) : glyph.length > 2);

function SymbolPicker({ searchQuery, onToast, keysRef }) {
    const { t } = useTranslation();
    return (
        <GlyphPicker
            data={symbolData}
            glyphKey="symbol"
            gridClass="symbol-grid"
            categoryLabel={(category) => (CATEGORY_KEYS[category] ? t(CATEGORY_KEYS[category]) : category)}
            isWide={isWide}
            matchCategory
            recentStorageKey="linvclip_recent_symbols"
            recentLabel={t("symbol.recent")}
            emptyLabel={t("symbol.no_results")}
            searchQuery={searchQuery}
            onToast={onToast}
            keysRef={keysRef}
        />
    );
}

export default SymbolPicker;
