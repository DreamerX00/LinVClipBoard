import { useTranslation } from "../i18n/index.jsx";
import emojiData from "../data/emojis.json";
import GlyphPicker from "./GlyphPicker.jsx";

/** Map the JSON category names to i18n keys */
const CATEGORY_KEYS = {
    "Smileys & Emotion": "emoji.smileys_emotion",
    "People & Body": "emoji.people_body",
    "Animals & Nature": "emoji.animals",
    "Food & Drink": "emoji.food",
    "Travel & Places": "emoji.travel",
    "Activities": "emoji.activities",
    "Objects": "emoji.objects",
    "Symbols": "emoji.symbols",
    "Flags": "emoji.flags",
};

function EmojiPicker({ searchQuery, onToast, keysRef }) {
    const { t } = useTranslation();
    return (
        <GlyphPicker
            data={emojiData}
            glyphKey="emoji"
            gridClass="emoji-grid"
            categoryLabel={(category) => (CATEGORY_KEYS[category] ? t(CATEGORY_KEYS[category]) : category)}
            recentStorageKey="linvclip_recent_emojis"
            recentLabel={t("emoji.recent")}
            emptyLabel={t("emoji.no_results")}
            searchQuery={searchQuery}
            onToast={onToast}
            keysRef={keysRef}
        />
    );
}

export default EmojiPicker;
