import { useCallback, useEffect, useRef } from "react";

const ACTIVE_CLASS = "cell-active";
const PAGE_ROWS = 4;

/**
 * Keyboard navigation for a grid (or list) of buttons marked `data-cell`
 * inside `containerRef`, while focus stays in the search box.
 *
 * The highlighted cell is tracked on the DOM (a class), not in React state:
 * the emoji grid has ~1800 cells and must not re-render per key press. Rows
 * are derived from layout, so it works for any column count and for grids
 * split into sections.
 *
 * The owning tab registers the returned handler in `keysRef`; App calls it
 * with a navigation action and gets `true` back if the grid consumed it.
 *
 * @param {object} opts
 * @param {{current: HTMLElement|null}} opts.containerRef
 * @param {{current: Function|null}} [opts.keysRef]  where to register the handler
 * @param {unknown} opts.resetKey  when this changes, the first cell becomes active
 */
export function useGridNav({ containerRef, keysRef, resetKey }) {
    const activeRef = useRef(null);
    // True once the user has moved with the arrows; until then Left/Right
    // belong to the caret in a non-empty search box.
    const engagedRef = useRef(false);

    const cells = useCallback(
        () => [...(containerRef.current?.querySelectorAll("[data-cell]") ?? [])],
        [containerRef]
    );

    const setActive = useCallback((el, { scroll = true } = {}) => {
        if (activeRef.current && activeRef.current !== el) {
            activeRef.current.classList.remove(ACTIVE_CLASS);
        }
        activeRef.current = el || null;
        if (!el) return;
        el.classList.add(ACTIVE_CLASS);
        if (scroll) el.scrollIntoView?.({ block: "nearest" });
    }, []);

    // New content → highlight the first cell, scrolled to the top.
    useEffect(() => {
        engagedRef.current = false;
        const container = containerRef.current;
        container?.querySelectorAll("." + ACTIVE_CLASS).forEach((n) => n.classList.remove(ACTIVE_CLASS));
        activeRef.current = null;
        if (container) container.scrollTop = 0;
        setActive(cells()[0], { scroll: false });
    }, [resetKey, cells, setActive, containerRef]);

    const handle = useCallback((action, e) => {
        const all = cells();
        if (all.length === 0) return false;
        let current = activeRef.current;
        if (!current || !current.isConnected) current = null;
        const index = current ? all.indexOf(current) : -1;

        const moveTo = (i) => {
            engagedRef.current = true;
            setActive(all[Math.max(0, Math.min(all.length - 1, i))]);
            return true;
        };

        // Nearest cell (by x position) `rows` rows below, or above if negative.
        const vertical = (rows) => {
            if (index < 0) return moveTo(0);
            const step = rows > 0 ? 1 : -1;
            const inRange = (i) => i >= 0 && i < all.length;
            const top = (i) => all[i].getBoundingClientRect().top;
            const startLeft = current.getBoundingClientRect().left;
            let target = index;
            let rowTop = top(index);
            let i = index + step;
            for (let left = Math.abs(rows); left > 0; left--) {
                while (inRange(i) && Math.abs(top(i) - rowTop) <= 1) i += step; // rest of this row
                if (!inRange(i)) break;
                rowTop = top(i);
                let bestDist = Infinity;
                while (inRange(i) && Math.abs(top(i) - rowTop) <= 1) {
                    const dist = Math.abs(all[i].getBoundingClientRect().left - startLeft);
                    if (dist < bestDist) {
                        bestDist = dist;
                        target = i;
                    }
                    i += step;
                }
            }
            return moveTo(target);
        };

        switch (action) {
            case "select_next": return vertical(1);
            case "select_prev": return vertical(-1);
            case "page_down": return vertical(PAGE_ROWS);
            case "page_up": return vertical(-PAGE_ROWS);
            case "select_first": return moveTo(0);
            case "select_last": return moveTo(all.length - 1);
            case "left":
            case "right": {
                const typing = Boolean(e?.target?.value);
                if (typing && !engagedRef.current) return false;
                return moveTo(index < 0 ? 0 : index + (action === "right" ? 1 : -1));
            }
            case "paste_selected":
                if (!current) return false;
                current.click();
                return true;
            default:
                return false;
        }
    }, [cells, setActive]);

    useEffect(() => {
        if (!keysRef) return undefined;
        keysRef.current = handle;
        return () => {
            if (keysRef.current === handle) keysRef.current = null;
        };
    }, [keysRef, handle]);

    return { setActive };
}
