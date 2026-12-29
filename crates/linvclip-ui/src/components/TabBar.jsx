import { useTranslation } from "../i18n/index.jsx";
import Icon from "./Icon.jsx";

export const TABS = [
    { id: "clipboard", icon: "clipboard", labelKey: "tabs.clipboard" },
    { id: "emojis",    icon: "smile",     labelKey: "tabs.emojis" },
    { id: "symbols",   icon: "sigma",     labelKey: "tabs.symbols" },
    { id: "gifs",      icon: "film",      labelKey: "tabs.gifs" },
    { id: "snippets",  icon: "snippet",   labelKey: "tabs.snippets" },
    { id: "colors",    icon: "palette",   labelKey: "tabs.colors" },
];

export const TAB_IDS = TABS.map((tab) => tab.id);

function TabBar({ activeTab, onTabChange }) {
    const { t } = useTranslation();

    return (
        <nav className="tab-bar" role="tablist" aria-label={t("tabs.label")} onMouseDown={(e) => e.preventDefault()}>
            {TABS.map((tab, i) => {
                const label = t(tab.labelKey);
                return (
                    <button
                        key={tab.id}
                        type="button"
                        role="tab"
                        id={`tab-${tab.id}`}
                        aria-selected={activeTab === tab.id}
                        aria-controls="tab-panel"
                        tabIndex={activeTab === tab.id ? 0 : -1}
                        className={`tab-btn${activeTab === tab.id ? " active" : ""}`}
                        onClick={() => onTabChange(tab.id)}
                        title={`${label} (Ctrl+${i + 1})`}
                    >
                        <Icon name={tab.icon} className="tab-icon" />
                        <span className="tab-label">{label}</span>
                    </button>
                );
            })}
        </nav>
    );
}

export default TabBar;
