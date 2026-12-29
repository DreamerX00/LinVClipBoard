/**
 * Date helpers for the clipboard list: a compact relative time for each row
 * and a day bucket ("Today", "Yesterday", a date) for group headers.
 */

const MIN = 60_000;
const HOUR = 60 * MIN;
const DAY = 24 * HOUR;

function startOfDay(ms) {
    const d = new Date(ms);
    d.setHours(0, 0, 0, 0);
    return d.getTime();
}

/** Whole calendar days between `then` and `now` (0 = same day). */
function dayDiff(then, now) {
    return Math.round((startOfDay(now) - startOfDay(then)) / DAY);
}

/**
 * Compact time for a list row.
 *
 * Same day: "now", "5m", "3h". Older: the time of day when the row sits
 * under a day header (`underDayHeader`), otherwise a short date — pinned
 * rows have no day header to give a bare time its meaning.
 * Returns "" for a missing or unparsable date.
 */
export function formatRelativeTime(dateStr, now = Date.now(), lang = undefined, { underDayHeader = false } = {}) {
    const then = Date.parse(dateStr);
    if (!dateStr || Number.isNaN(then)) return "";
    const diff = Math.max(0, now - then);
    if (diff < MIN) return "now";
    if (diff < HOUR) return `${Math.floor(diff / MIN)}m`;
    if (dayDiff(then, now) <= 0) return `${Math.floor(diff / HOUR)}h`;
    const date = new Date(then);
    if (underDayHeader) {
        return date.toLocaleTimeString(lang, { hour: "2-digit", minute: "2-digit" });
    }
    const sameYear = date.getFullYear() === new Date(now).getFullYear();
    return date.toLocaleDateString(lang, { month: "short", day: "numeric", year: sameYear ? undefined : "2-digit" });
}

/** Full timestamp for tooltips. */
export function formatFullTime(dateStr, lang = undefined) {
    const then = Date.parse(dateStr);
    if (!dateStr || Number.isNaN(then)) return "";
    return new Date(then).toLocaleString(lang, { dateStyle: "medium", timeStyle: "medium" });
}

/**
 * Bucket an item for group headers.
 * @returns {{ key: string, kind: "pinned"|"today"|"yesterday"|"date", label?: string }}
 */
export function dateGroup(item, now = Date.now(), lang = undefined) {
    if (item.pinned) return { key: "pinned", kind: "pinned" };
    const then = Date.parse(item.created_at);
    if (Number.isNaN(then)) return { key: "unknown", kind: "date", label: "" };
    const days = dayDiff(then, now);
    if (days <= 0) return { key: "today", kind: "today" };
    if (days === 1) return { key: "yesterday", kind: "yesterday" };
    const date = new Date(then);
    const sameYear = date.getFullYear() === new Date(now).getFullYear();
    const label = date.toLocaleDateString(lang, {
        weekday: days < 7 ? "long" : undefined,
        month: "short",
        day: "numeric",
        year: sameYear ? undefined : "numeric",
    });
    return { key: `d${startOfDay(then)}`, kind: "date", label };
}
