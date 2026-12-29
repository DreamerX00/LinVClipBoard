/**
 * Pure helpers for the clipboard item list.
 */

const FILTER_TYPES = {
    text: "plain_text",
    image: "image",
    html: "html",
    uri: "uri",
    files: "files",
};

/** Client-side filter for the pills above the list. */
export function filterItems(items, filterType) {
    if (!filterType || filterType === "all") return items;
    if (filterType === "pinned") return items.filter((item) => item.pinned);
    const type = FILTER_TYPES[filterType];
    return type ? items.filter((item) => item.content_type === type) : items;
}

const ITEM_FIELDS = ["content_type", "content", "preview_text", "created_at", "pinned", "tags"];

function sameItem(a, b) {
    return ITEM_FIELDS.every((f) => a[f] === b[f]);
}

/**
 * Merge a freshly fetched list into the previous one, reusing the previous
 * object for every item that did not change. Memoized rows then skip
 * re-rendering, and if nothing changed at all the previous array itself is
 * returned so React bails out of the update entirely.
 */
export function reconcileItems(prev, next) {
    if (!prev || prev.length === 0) return next;
    const byId = new Map(prev.map((item) => [item.id, item]));
    let changed = prev.length !== next.length;
    const merged = next.map((item, i) => {
        const old = byId.get(item.id);
        const keep = old && sameItem(old, item) ? old : item;
        if (keep !== prev[i]) changed = true;
        return keep;
    });
    return changed ? merged : prev;
}

/** Parse the JSON-encoded tag list stored on an item. */
export function parseTags(item) {
    try {
        const tags = JSON.parse(item?.tags || "[]");
        return Array.isArray(tags) ? tags : [];
    } catch {
        return [];
    }
}
