import { forwardRef } from "react";
import { useTranslation } from "../i18n/index.jsx";
import Icon from "./Icon.jsx";

const SearchBar = forwardRef(function SearchBar(
    { value, onChange, placeholder, onFocus, onBlur, showRegex, isRegex, onToggleRegex, error },
    ref
) {
    const { t } = useTranslation();

    return (
        <div className={`search-bar${error ? " search-bar-error" : ""}`} role="search">
            <Icon name="search" className="search-icon" />
            <input
                ref={ref}
                type="text"
                className="search-input"
                placeholder={placeholder}
                value={value}
                onChange={(e) => onChange(e.target.value)}
                onFocus={onFocus}
                onBlur={onBlur}
                autoComplete="off"
                autoCorrect="off"
                autoCapitalize="off"
                spellCheck="false"
                aria-label={placeholder}
                aria-invalid={error ? "true" : undefined}
                role="searchbox"
            />
            {value && (
                <button
                    type="button"
                    className="search-btn"
                    onClick={() => onChange("")}
                    title={t("search.clear")}
                    aria-label={t("search.clear")}
                >
                    <Icon name="x" />
                </button>
            )}
            {showRegex && (
                <button
                    type="button"
                    className={`search-btn search-regex-toggle${isRegex ? " active" : ""}`}
                    onClick={onToggleRegex}
                    title={t("search.regex")}
                    aria-label={t("search.regex")}
                    aria-pressed={isRegex}
                >
                    .*
                </button>
            )}
        </div>
    );
});

export default SearchBar;
