import { useTranslation } from "../i18n/index.jsx";

const FILTERS = [
    { id: "all",    labelKey: "filters.all" },
    { id: "text",   labelKey: "filters.text" },
    { id: "image",  labelKey: "filters.images" },
    { id: "html",   labelKey: "filters.html" },
    { id: "uri",    labelKey: "filters.links" },
    { id: "files",  labelKey: "filters.files" },
    { id: "pinned", labelKey: "filters.pinned" },
];

function FilterPills({ activeFilter, onFilterChange }) {
    const { t } = useTranslation();

    return (
        <div className="filter-pills" role="radiogroup" aria-label={t("filters.label")}>
            {FILTERS.map((f) => (
                <button
                    key={f.id}
                    type="button"
                    role="radio"
                    aria-checked={activeFilter === f.id}
                    className={`pill${activeFilter === f.id ? " pill-active" : ""}`}
                    // Keep keyboard focus in the search box when a pill is clicked.
                    onMouseDown={(e) => e.preventDefault()}
                    onClick={() => onFilterChange(f.id)}
                >
                    {t(f.labelKey)}
                </button>
            ))}
        </div>
    );
}

export default FilterPills;
