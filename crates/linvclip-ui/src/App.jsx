import { useState, useEffect, useCallback, useMemo, useRef, lazy, Suspense } from "react";
import { createPortal } from "react-dom";
import { getCurrentWindow } from "@tauri-apps/api/window";
import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { useTranslation } from "./i18n/index.jsx";
import { useZoom } from "./hooks/useZoom.js";
import { useWindowSize } from "./hooks/useWindowSize.js";
import { useConfig } from "./contexts/ConfigContext.jsx";
import { useKeybindings } from "./contexts/KeybindingContext.jsx";
import { filterItems, reconcileItems } from "./utils/items.js";
import { forgetThumbnail } from "./utils/thumbnails.js";
import { hasOpenModal, useOverlayPinned, useAnyModalOpen } from "./utils/overlayStore.js";
import { replayRemoteInput } from "./utils/remoteInput.js";
import AppHeader from "./components/AppHeader";
import TabBar, { TAB_IDS } from "./components/TabBar";
import SearchBar from "./components/SearchBar";
import ClipboardList from "./components/ClipboardList";
import { ListSkeleton, EmptyState, DaemonOffline } from "./components/ListState";
import EmojiPicker from "./components/EmojiPicker";
import SymbolPicker from "./components/SymbolPicker";
import GifPicker from "./components/GifPicker";
import FilterPills from "./components/FilterPills";
import Footer from "./components/Footer";
import SettingsPanel from "./components/SettingsPanel";
import ConfirmDialog from "./components/ConfirmDialog";
import ContextMenu from "./components/ContextMenu";
import QrModal from "./components/QrModal";
import SelectionBar from "./components/SelectionBar";
import SnippetPicker from "./components/SnippetPicker";
import ColorPicker from "./components/ColorPicker";
import CheatSheet from "./components/CheatSheet";
import Icon from "./components/Icon";

const PreviewPane = lazy(() => import("./components/PreviewPane"));

const PAGE_SIZE = 30;
/** With a type filter on, pages are bigger and load until the view has enough rows. */
const FILTERED_PAGE_SIZE = 100;
const FILTERED_MIN_ROWS = 15;
const FILTERED_SCAN_LIMIT = 1000;
const PAGE_JUMP = 8;
const SEARCH_DEBOUNCE_MS = 200;
const REFRESH_MS = 5000;
const OFFLINE_RETRY_MS = 2000;
const TOAST_MS = 1800;

/** Actions that move within / act on whatever the active tab shows. */
const NAV_ACTIONS = new Set([
    "select_next", "select_prev", "select_first", "select_last", "page_down", "page_up", "paste_selected",
]);
/** Actions that only make sense for the clipboard list. */
const LIST_ONLY_ACTIONS = new Set([
    "delete_selected", "pin_selected", "copy_selected", "toggle_preview", "close_preview",
    "context_menu", "select_all", "vim_toggle_select",
]);

const TAB_BY_ACTION = {
    tab_clipboard: "clipboard",
    tab_emojis: "emojis",
    tab_symbols: "symbols",
    tab_gifs: "gifs",
    tab_snippets: "snippets",
    tab_colors: "colors",
};

const FILTER_LABEL_KEYS = {
    text: "filters.text",
    image: "filters.images",
    html: "filters.html",
    uri: "filters.links",
    files: "filters.files",
    pinned: "filters.pinned",
};

function App() {
    const { t } = useTranslation();
    const { zoomIn, zoomOut, zoomReset } = useZoom();
    const { config, ui, status: configStatus, reload: reloadConfig, prefs, setPrefs } = useConfig();
    const { resolveAction, vimMode, vimState, setVimState, handleSearchFocus, handleSearchBlur } = useKeybindings();

    const [activeTab, setActiveTab] = useState("clipboard");
    const [filterType, setFilterType] = useState("all");
    const [items, setItems] = useState([]);
    const [total, setTotal] = useState(null);
    const [searchQuery, setSearchQuery] = useState("");
    const [isRegex, setIsRegex] = useState(false);
    const [loading, setLoading] = useState(true);
    const [loadingMore, setLoadingMore] = useState(false);
    // "unknown" until the first response; "offline" = daemon unreachable;
    // "error" = daemon is up but the request failed.
    const [connection, setConnection] = useState({ status: "unknown", message: null });
    const [startingDaemon, setStartingDaemon] = useState(false);
    const [searchError, setSearchError] = useState(null);
    const [selectedIndex, setSelectedIndex] = useState(0);
    const [selectedIds, setSelectedIds] = useState(() => new Set());
    const [toast, setToast] = useState(null);
    // Shown without keyboard focus over the Windows taskbar Search.
    const [passive, setPassive] = useState(false);
    const [showSettings, setShowSettings] = useState(false);
    const [showCheatSheet, setShowCheatSheet] = useState(false);
    const [confirm, setConfirm] = useState(null); // { message, confirmLabel?, onConfirm }
    const [ctxMenu, setCtxMenu] = useState(null); // { item, x, y }
    const [qrText, setQrText] = useState(null);
    const [snippetInitContent, setSnippetInitContent] = useState(null);
    const [now, setNow] = useState(() => Date.now());

    const showPreview = prefs.showPreview;
    const searchRef = useRef(null);
    const listRef = useRef(null);
    /** Key handler registered by the active non-clipboard tab (grid / list navigation). */
    const tabKeysRef = useRef(null);

    const filteredItems = useMemo(() => filterItems(items, filterType), [items, filterType]);
    const listVisible = activeTab === "clipboard" && connection.status !== "offline" && connection.status !== "error" && !searchError;

    // ── Refs mirroring state, so long-lived handlers never go stale ──
    const itemsRef = useRef(items);
    const visibleItemsRef = useRef(filteredItems);
    const selectedIndexRef = useRef(selectedIndex);
    const selectedIdRef = useRef(null);
    const selectedIdsRef = useRef(selectedIds);
    const searchQueryRef = useRef(searchQuery);
    const isRegexRef = useRef(isRegex);
    const filterTypeRef = useRef(filterType);
    const activeTabRef = useRef(activeTab);
    const vimModeRef = useRef(vimMode);
    const connectionRef = useRef(connection);
    useEffect(() => { itemsRef.current = items; }, [items]);
    useEffect(() => { visibleItemsRef.current = listVisible ? filteredItems : []; }, [filteredItems, listVisible]);
    useEffect(() => { selectedIndexRef.current = selectedIndex; }, [selectedIndex]);
    useEffect(() => { selectedIdsRef.current = selectedIds; }, [selectedIds]);
    useEffect(() => { searchQueryRef.current = searchQuery; }, [searchQuery]);
    useEffect(() => { isRegexRef.current = isRegex; }, [isRegex]);
    useEffect(() => { filterTypeRef.current = filterType; }, [filterType]);
    useEffect(() => { activeTabRef.current = activeTab; }, [activeTab]);
    useEffect(() => { vimModeRef.current = vimMode; }, [vimMode]);
    useEffect(() => { connectionRef.current = connection; }, [connection]);

    // ── Toast ──
    const toastTimer = useRef(null);
    const showToast = useCallback((message, kind = "success") => {
        if (!message) return;
        setToast({ message: String(message), kind, id: Date.now() });
        if (toastTimer.current) clearTimeout(toastTimer.current);
        toastTimer.current = setTimeout(() => setToast(null), TOAST_MS);
    }, []);
    useEffect(() => () => clearTimeout(toastTimer.current), []);

    // ── Selection ──
    /** Move the keyboard selection; remembers the item so a refresh can follow it. */
    const select = useCallback((index) => {
        const list = visibleItemsRef.current;
        const clamped = Math.max(0, Math.min(index, list.length - 1));
        selectedIndexRef.current = clamped;
        // The top row means "newest", not a particular item: stay on top when new items arrive.
        selectedIdRef.current = clamped > 0 ? list[clamped]?.id ?? null : null;
        setSelectedIndex(clamped);
    }, []);

    const resetSelection = useCallback(() => {
        selectedIdRef.current = null;
        selectedIndexRef.current = 0;
        setSelectedIndex(0);
        if (listRef.current) listRef.current.scrollTop = 0;
    }, []);

    // Whenever the visible list changes (refresh, delete, filter), keep the
    // selection on the same item if it is still there, otherwise clamp it.
    useEffect(() => {
        const id = selectedIdRef.current;
        let index = id ? filteredItems.findIndex((item) => item.id === id) : -1;
        if (index < 0) index = Math.max(0, Math.min(selectedIndexRef.current, filteredItems.length - 1));
        selectedIdRef.current = index > 0 ? filteredItems[index]?.id ?? null : null;
        selectedIndexRef.current = index;
        setSelectedIndex(index);
    }, [filteredItems]);

    // A new search or filter is a new list: start from the top.
    useEffect(() => {
        resetSelection();
    }, [searchQuery, isRegex, filterType, resetSelection]);

    // ── Fetching ──
    const requestIdRef = useRef(0);
    const inFlightRef = useRef(false);

    /** Work out why a request failed: daemon down, or just this request. */
    const classifyFailure = useCallback(async (err, searching) => {
        const text = String(err?.message ?? err);
        try {
            const daemon = await invoke("daemon_status");
            if (daemon && daemon.running === false) {
                return { status: "offline", message: daemon.message || text };
            }
            if (daemon && daemon.running === true) {
                return searching ? { searchError: text } : { status: "error", message: text };
            }
        } catch {
            // Backend without daemon_status — fall through to the heuristic.
        }
        return searching && isRegexRef.current ? { searchError: text } : { status: "offline", message: text };
    }, []);

    /**
     * mode "reset":   first page for the current query (shows the skeleton if the list is empty)
     * mode "refresh": silent re-fetch of everything already loaded
     * mode "more":    next page
     */
    const fetchItems = useCallback(async (mode = "reset") => {
        if (mode !== "reset" && inFlightRef.current) return;
        const id = ++requestIdRef.current;
        inFlightRef.current = true;
        const query = searchQueryRef.current;
        const searching = Boolean(query.trim());

        let offset = 0;
        let limit = PAGE_SIZE;
        if (mode === "refresh") limit = Math.max(PAGE_SIZE, itemsRef.current.length);
        if (mode === "more") {
            offset = itemsRef.current.length;
            if (filterTypeRef.current !== "all") limit = FILTERED_PAGE_SIZE;
            setLoadingMore(true);
        }
        if (mode === "reset") setLoading(true);

        try {
            let result;
            if (!searching) {
                result = await invoke("get_items", { offset, limit });
            } else if (isRegexRef.current) {
                result = await invoke("search_items_regex", { pattern: query, limit, offset });
            } else {
                result = await invoke("search_items", { query, limit, offset });
            }
            if (id !== requestIdRef.current) return; // superseded by a newer query
            const fetched = Array.isArray(result?.items) ? result.items : [];
            setItems((prev) => {
                if (mode !== "more") return reconcileItems(prev, fetched);
                const seen = new Set(prev.map((i) => i.id));
                const additions = fetched.filter((i) => !seen.has(i.id));
                return additions.length ? [...prev, ...additions] : prev;
            });
            setTotal(typeof result?.total === "number" ? result.total : fetched.length);
            setSearchError(null);
            setConnection((prev) => (prev.status === "ok" ? prev : { status: "ok", message: null }));
        } catch (err) {
            if (id !== requestIdRef.current) return;
            console.error("Failed to fetch items:", err);
            const failure = await classifyFailure(err, searching);
            if (id !== requestIdRef.current) return;
            if (failure.searchError) {
                setSearchError(failure.searchError);
            } else {
                setSearchError(null);
                setConnection((prev) =>
                    prev.status === failure.status && prev.message === failure.message ? prev : failure
                );
            }
        } finally {
            if (id === requestIdRef.current) {
                inFlightRef.current = false;
                setLoading(false);
                setLoadingMore(false);
            }
        }
    }, [classifyFailure]);

    // Fetch on mount and (debounced) whenever the clipboard query changes.
    const firstFetch = useRef(true);
    useEffect(() => {
        if (activeTab !== "clipboard") return undefined;
        if (firstFetch.current) {
            firstFetch.current = false;
            fetchItems("reset");
            return undefined;
        }
        const timer = setTimeout(() => fetchItems("reset"), SEARCH_DEBOUNCE_MS);
        return () => clearTimeout(timer);
    }, [searchQuery, isRegex, activeTab, fetchItems]);

    // The type filter is applied client-side, so a filtered view can be short
    // (or empty) while matching items sit on pages not loaded yet: keep
    // loading until there are enough rows to fill the list.
    const hasMore = typeof total === "number" && items.length < total;
    useEffect(() => {
        if (
            filterType !== "all" && hasMore && !loading && !loadingMore && listVisible &&
            filteredItems.length < FILTERED_MIN_ROWS && items.length < FILTERED_SCAN_LIMIT
        ) {
            fetchItems("more");
        }
    }, [filterType, hasMore, loading, loadingMore, listVisible, filteredItems.length, items.length, fetchItems]);

    // Push updates from the daemon, plus a polling fallback. While the daemon
    // is unreachable the poll runs faster, so the list comes back by itself.
    const offline = connection.status === "offline" || connection.status === "error";
    useEffect(() => {
        const refresh = () => {
            if (document.hidden || activeTabRef.current !== "clipboard") return;
            fetchItems("refresh");
        };
        let unlisten;
        let cancelled = false;
        Promise.resolve(listen("clipboard-updated", refresh))
            .then((fn) => {
                if (cancelled) fn?.();
                else unlisten = fn;
            })
            .catch(() => {});
        const interval = setInterval(refresh, offline ? OFFLINE_RETRY_MS : REFRESH_MS);
        return () => {
            cancelled = true;
            clearInterval(interval);
            unlisten?.();
        };
    }, [fetchItems, offline]);

    // Once the daemon is back, pick up the config if it never loaded.
    useEffect(() => {
        if (connection.status === "ok" && configStatus === "error") reloadConfig();
    }, [connection.status, configStatus, reloadConfig]);

    // Keep relative times fresh.
    useEffect(() => {
        const timer = setInterval(() => setNow(Date.now()), 60_000);
        return () => clearInterval(timer);
    }, []);

    const handleStartDaemon = useCallback(async () => {
        setStartingDaemon(true);
        try {
            const result = await invoke("start_daemon");
            if (result?.running) {
                await fetchItems("reset");
            } else {
                setConnection({ status: "offline", message: result?.message || t("daemon.start_failed") });
            }
        } catch (err) {
            setConnection({ status: "offline", message: String(err) });
        } finally {
            setStartingDaemon(false);
        }
    }, [fetchItems, t]);

    // ── Window ──
    const hideWindow = useCallback(async () => {
        try {
            await invoke("hide_overlay");
        } catch {
            // Backend without hide_overlay: plain hide.
            try { await getCurrentWindow().hide(); } catch (err) { console.error("Hide failed:", err); }
        }
    }, []);

    useWindowSize({
        ready: configStatus === "ready",
        width: ui.window_width,
        height: ui.window_height,
        previewOpen: showPreview,
        previewWidth: prefs.previewWidth,
    });

    // Tell the backend when something that must survive focus loss is open.
    const overlayPinned = useOverlayPinned();
    const pinnedSent = useRef(false);
    useEffect(() => {
        if (pinnedSent.current === overlayPinned) return;
        pinnedSent.current = overlayPinned;
        invoke("set_overlay_pinned", { pinned: overlayPinned }).catch(() => {});
    }, [overlayPinned]);

    const focusSearch = useCallback(() => {
        searchRef.current?.focus({ preventScroll: true });
    }, []);

    // Every time the overlay is shown it starts fresh: clipboard tab, empty
    // search, first item selected, scrolled to the top, ready to type.
    useEffect(() => {
        let unlisten;
        let cancelled = false;
        const onShown = (event) => {
            setPassive(Boolean(event?.payload?.passive));
            setActiveTab("clipboard");
            activeTabRef.current = "clipboard";
            setSearchQuery("");
            searchQueryRef.current = "";
            setFilterType("all");
            setSelectedIds(new Set());
            setCtxMenu(null);
            setToast(null);
            setNow(Date.now());
            resetSelection();
            fetchItems("refresh");
            if (!hasOpenModal() && !vimModeRef.current) {
                // After React has re-rendered the search bar for the clipboard tab.
                requestAnimationFrame(focusSearch);
            }
        };
        Promise.resolve(listen("overlay-shown", onShown))
            .then((fn) => {
                if (cancelled) fn?.();
                else unlisten = fn;
            })
            .catch(() => {});
        return () => {
            cancelled = true;
            unlisten?.();
        };
    }, [fetchItems, resetSelection, focusSearch]);

    // Windows, over the taskbar Search: the overlay is shown without focus
    // (taking it would close Search), and the backend forwards the clicks
    // and navigation keys meant for it.
    useEffect(() => {
        let unlisten;
        let cancelled = false;
        Promise.resolve(listen("overlay-remote-input", (event) => replayRemoteInput(event?.payload)))
            .then((fn) => {
                if (cancelled) fn?.();
                else unlisten = fn;
            })
            .catch(() => {});
        return () => {
            cancelled = true;
            unlisten?.();
        };
    }, []);

    // Typing is the primary interaction: the search box has focus on start,
    // after every tab switch and whenever the last dialog / menu closes
    // (vim mode starts in normal mode instead).
    const anyModalOpen = useAnyModalOpen();
    useEffect(() => {
        // `anyModalOpen` re-runs this when a layer closes; the live check covers
        // a layer that opened in the same commit (e.g. the snippet editor).
        if (!anyModalOpen && !hasOpenModal() && !vimModeRef.current) focusSearch();
    }, [activeTab, anyModalOpen, focusSearch]);

    // ── Item actions ──
    const handlePaste = useCallback(async (id) => {
        try {
            await invoke("paste_item", { id });
        } catch (err) {
            console.error("Paste failed:", err);
            showToast(t("clipboard.copy_failed"), "error");
            fetchItems("refresh"); // surfaces the offline state if that is the reason
            return;
        }
        try {
            // Hides the overlay, refocuses the previous app and pastes there.
            const outcome = await invoke("finish_paste");
            if (outcome === "copied") showToast(t("clipboard.copied_press_paste"), "success");
        } catch {
            // Backend without finish_paste: the item is on the clipboard.
            showToast(t("clipboard.copied"), "success");
            hideWindow();
        }
    }, [fetchItems, hideWindow, showToast, t]);

    /** Put the item on the clipboard without closing or pasting. */
    const handleCopyOnly = useCallback(async (id) => {
        try {
            await invoke("paste_item", { id });
            showToast(t("clipboard.copied"), "success");
        } catch {
            showToast(t("clipboard.copy_failed"), "error");
        }
    }, [showToast, t]);

    const handlePin = useCallback(async (id) => {
        try {
            await invoke("pin_item", { id });
            setItems((prev) => prev.map((item) => (item.id === id ? { ...item, pinned: !item.pinned } : item)));
            fetchItems("refresh"); // pinned items sort first
        } catch (err) {
            showToast(String(err), "error");
        }
    }, [fetchItems, showToast]);

    const handleDelete = useCallback(async (id) => {
        try {
            await invoke("delete_item", { id });
            forgetThumbnail(id);
            setItems((prev) => prev.filter((item) => item.id !== id));
            setTotal((n) => (typeof n === "number" ? Math.max(0, n - 1) : n));
            setSelectedIds((prev) => {
                if (!prev.has(id)) return prev;
                const next = new Set(prev);
                next.delete(id);
                return next;
            });
        } catch (err) {
            showToast(String(err), "error");
        }
    }, [showToast]);

    const handleLoadMore = useCallback(() => {
        fetchItems("more");
    }, [fetchItems]);

    const requestClearAll = useCallback(() => {
        setConfirm({
            message: t("confirm.clear_all"),
            onConfirm: async () => {
                try {
                    await invoke("clear_all");
                    showToast(t("clipboard.cleared"), "success");
                } catch (err) {
                    showToast(String(err), "error");
                }
                fetchItems("reset");
            },
        });
    }, [fetchItems, showToast, t]);

    const handleContextMenu = useCallback((e, item) => {
        // Make the row the menu belongs to the selected one.
        const index = visibleItemsRef.current.findIndex((it) => it.id === item.id);
        if (index >= 0) select(index);
        setCtxMenu({ item, x: e.clientX, y: e.clientY });
    }, [select]);

    const closeCtxMenu = useCallback(() => setCtxMenu(null), []);

    /** Replace one item in place (after tag / OCR changes). */
    const handleItemUpdate = useCallback((updated) => {
        if (!updated?.id) return;
        setItems((prev) => prev.map((it) => (it.id === updated.id ? updated : it)));
    }, []);

    const handleSelectToggle = useCallback((id) => {
        setSelectedIds((prev) => {
            const next = new Set(prev);
            if (next.has(id)) next.delete(id);
            else next.add(id);
            return next;
        });
    }, []);

    const handleSelectRange = useCallback((toIndex) => {
        const list = visibleItemsRef.current;
        const from = Math.min(selectedIndexRef.current, toIndex);
        const to = Math.max(selectedIndexRef.current, toIndex);
        setSelectedIds((prev) => {
            const next = new Set(prev);
            for (let i = from; i <= to; i++) {
                if (list[i]) next.add(list[i].id);
            }
            return next;
        });
    }, []);

    const clearSelection = useCallback(() => setSelectedIds(new Set()), []);

    const togglePreview = useCallback(() => {
        setPrefs((prev) => ({ showPreview: !prev.showPreview }));
    }, [setPrefs]);

    const changeTab = useCallback((tab) => {
        if (tab === activeTabRef.current) return;
        activeTabRef.current = tab;
        setActiveTab(tab);
        // Each tab searches something different.
        setSearchQuery("");
        searchQueryRef.current = "";
        setFilterType("all");
        setSelectedIds(new Set());
    }, []);

    // ── Global keyboard handler ──
    // One listener for the app; refs keep it current without re-attaching.
    const actionsRef = useRef({});
    useEffect(() => {
        actionsRef.current = {
            handlePaste, handleCopyOnly, handlePin, handleDelete, hideWindow, togglePreview,
            changeTab, select, focusSearch, zoomIn, zoomOut, zoomReset, setPrefs, setVimState,
        };
    });

    useEffect(() => {
        const handleKeyDown = (e) => {
            // Dialogs, panels and menus own the keyboard while they are open.
            if (hasOpenModal() || e.defaultPrevented) return;
            const actions = actionsRef.current;
            const tab = activeTabRef.current;
            const onList = tab === "clipboard";

            // Left/Right inside a picker grid (plain arrows are otherwise the preview toggle).
            if (!onList && (e.key === "ArrowLeft" || e.key === "ArrowRight") && !e.ctrlKey && !e.altKey && !e.metaKey && !e.shiftKey) {
                const el = document.activeElement;
                const inOtherField = el && el !== searchRef.current && /^(INPUT|TEXTAREA|SELECT)$/.test(el.tagName);
                if (!inOtherField && tabKeysRef.current?.(e.key === "ArrowLeft" ? "left" : "right", e)) {
                    e.preventDefault();
                    e.stopPropagation();
                    return;
                }
            }

            const result = resolveAction(e);
            if (!result) return;
            const { action } = result;

            // Nothing may act on a list that is not on screen.
            if (!onList) {
                if (LIST_ONLY_ACTIONS.has(action)) return;
                if (NAV_ACTIONS.has(action)) {
                    if (tabKeysRef.current?.(action, e)) {
                        e.preventDefault();
                        e.stopPropagation();
                    }
                    return;
                }
            }

            if (result.preventDefault) {
                e.preventDefault();
                e.stopPropagation();
            }

            const list = visibleItemsRef.current;
            const index = selectedIndexRef.current;
            const current = list[index];

            switch (action) {
                case "close_window":
                case "exit_search":
                    if (selectedIdsRef.current.size > 0) {
                        setSelectedIds(new Set());
                    } else if (action === "exit_search") {
                        document.activeElement?.blur?.();
                        actions.setVimState("normal");
                    } else if (searchQueryRef.current) {
                        setSearchQuery("");
                    } else {
                        actions.hideWindow();
                    }
                    break;
                case "blur_input":
                    document.activeElement?.blur?.();
                    break;
                case "type_to_search":
                    actions.focusSearch();
                    break;
                case "search_focus":
                    actions.focusSearch();
                    break;
                case "clear_search":
                    setSearchQuery("");
                    break;
                case "select_next": actions.select(index + 1); break;
                case "select_prev": actions.select(index - 1); break;
                case "select_first": actions.select(0); break;
                case "select_last": actions.select(list.length - 1); break;
                case "page_down": actions.select(index + PAGE_JUMP); break;
                case "page_up": actions.select(index - PAGE_JUMP); break;
                case "paste_selected":
                    if (current) actions.handlePaste(current.id);
                    break;
                case "copy_selected":
                    if (current) actions.handleCopyOnly(current.id);
                    break;
                case "delete_selected":
                    if (current) actions.handleDelete(current.id);
                    break;
                case "pin_selected":
                    if (current) actions.handlePin(current.id);
                    break;
                case "toggle_preview":
                    actions.togglePreview();
                    break;
                case "close_preview":
                    actions.setPrefs({ showPreview: false });
                    break;
                case "context_menu":
                    if (current) {
                        const rect = listRef.current
                            ?.querySelector(`[data-index="${index}"]`)
                            ?.getBoundingClientRect();
                        if (rect) setCtxMenu({ item: current, x: rect.left + 40, y: rect.top + 12 });
                    }
                    break;
                case "select_all":
                    setSelectedIds(new Set(list.map((it) => it.id)));
                    break;
                case "vim_toggle_select":
                    if (current) {
                        setSelectedIds((prev) => {
                            const next = new Set(prev);
                            if (next.has(current.id)) next.delete(current.id);
                            else next.add(current.id);
                            return next;
                        });
                    }
                    break;
                case "tab_next":
                case "tab_prev": {
                    const step = action === "tab_next" ? 1 : -1;
                    const at = TAB_IDS.indexOf(tab);
                    actions.changeTab(TAB_IDS[(at + step + TAB_IDS.length) % TAB_IDS.length]);
                    break;
                }
                case "show_cheatsheet":
                    setShowCheatSheet(true);
                    break;
                case "zoom_in": actions.zoomIn(); break;
                case "zoom_out": actions.zoomOut(); break;
                case "zoom_reset": actions.zoomReset(); break;
                default:
                    if (TAB_BY_ACTION[action]) actions.changeTab(TAB_BY_ACTION[action]);
            }
        };

        document.addEventListener("keydown", handleKeyDown, true);
        return () => document.removeEventListener("keydown", handleKeyDown, true);
    }, [resolveAction]);

    // ── Render ──
    const searchPlaceholder = {
        clipboard: t("search.placeholder_clipboard"),
        emojis: t("search.placeholder_emojis"),
        symbols: t("search.placeholder_symbols"),
        gifs: t("search.placeholder_gifs"),
        snippets: t("snippets.search"),
    }[activeTab];

    const previewItem = showPreview && listVisible ? filteredItems[selectedIndex] ?? null : null;
    const renderClipboardBody = () => {
        if (connection.status === "offline") {
            return (
                <DaemonOffline
                    message={connection.message}
                    starting={startingDaemon}
                    onStart={handleStartDaemon}
                    onRetry={() => fetchItems("reset")}
                />
            );
        }
        if (loading && items.length === 0 && !searchError && connection.status !== "error") {
            return <ListSkeleton />;
        }
        if (searchError) {
            return <EmptyState icon="alert" tone="warning" title={t("search.failed")} detail={searchError} />;
        }
        if (connection.status === "error") {
            return (
                <EmptyState icon="alert" tone="warning" title={t("clipboard.load_failed")} detail={connection.message}>
                    <button type="button" className="btn" onClick={() => fetchItems("reset")}>
                        <Icon name="refresh" /> {t("daemon.retry")}
                    </button>
                </EmptyState>
            );
        }
        if (filteredItems.length === 0) {
            if (searchQuery.trim()) {
                return (
                    <EmptyState icon="search" title={t("search.no_results")} detail={`“${searchQuery.trim()}”`}>
                        <button type="button" className="btn" onClick={() => { setSearchQuery(""); focusSearch(); }}>
                            {t("search.clear")}
                        </button>
                    </EmptyState>
                );
            }
            if (filterType !== "all") {
                return (
                    <EmptyState
                        icon="search"
                        title={t("filters.none_match").replace("{filter}", t(FILTER_LABEL_KEYS[filterType]))}
                    >
                        {hasMore ? (
                            <button type="button" className="btn" onClick={handleLoadMore} disabled={loadingMore}>
                                {t("clipboard.load_more")}
                            </button>
                        ) : (
                            <button type="button" className="btn" onClick={() => setFilterType("all")}>
                                {t("filters.show_all")}
                            </button>
                        )}
                    </EmptyState>
                );
            }
            return <EmptyState icon="clipboard" title={t("clipboard.empty_title")} detail={t("clipboard.empty_sub")} />;
        }
        return (
            <ClipboardList
                items={filteredItems}
                selectedIndex={selectedIndex}
                now={now}
                listRef={listRef}
                onPaste={handlePaste}
                onPin={handlePin}
                onDelete={handleDelete}
                onLoadMore={handleLoadMore}
                loadingMore={loadingMore}
                hasMore={hasMore}
                onContextMenu={handleContextMenu}
                selectedIds={selectedIds}
                onSelectToggle={handleSelectToggle}
                onSelectRange={handleSelectRange}
                smartPaste={config?.features?.smart_paste ?? true}
                redact={config?.features?.redact_sensitive ?? true}
                onToast={showToast}
                onItemUpdate={handleItemUpdate}
            />
        );
    };

    const consumeSnippetInit = useCallback(() => setSnippetInitContent(null), []);

    return (
        <div className="app" role="application" aria-label={t("app.title")}>
            <AppHeader
                onOpenSettings={() => setShowSettings(true)}
                onClearAll={requestClearAll}
                showPreview={showPreview}
                onTogglePreview={togglePreview}
                onClose={hideWindow}
            />

            <TabBar activeTab={activeTab} onTabChange={changeTab} />

            {activeTab !== "colors" && (
                <SearchBar
                    ref={searchRef}
                    value={searchQuery}
                    onChange={setSearchQuery}
                    placeholder={searchPlaceholder}
                    onFocus={handleSearchFocus}
                    onBlur={handleSearchBlur}
                    showRegex={activeTab === "clipboard"}
                    isRegex={isRegex}
                    onToggleRegex={() => setIsRegex((r) => !r)}
                    error={activeTab === "clipboard" && Boolean(searchError)}
                />
            )}

            <main
                id="tab-panel"
                className="app-main"
                role="tabpanel"
                aria-labelledby={`tab-${activeTab}`}
                style={{ "--list-width": `${ui.window_width}px`, "--preview-width": `${prefs.previewWidth}px` }}
            >
                <div className="main-list">
                    {activeTab === "clipboard" && (
                        <>
                            {connection.status !== "offline" && (
                                <FilterPills activeFilter={filterType} onFilterChange={setFilterType} />
                            )}
                            {renderClipboardBody()}
                            <SelectionBar
                                selectedIds={selectedIds}
                                items={filteredItems}
                                onClearSelection={clearSelection}
                                onItemsChanged={() => fetchItems("refresh")}
                                onToast={showToast}
                                onConfirm={setConfirm}
                            />
                        </>
                    )}
                    {activeTab === "emojis" && (
                        <EmojiPicker searchQuery={searchQuery} onToast={showToast} keysRef={tabKeysRef} />
                    )}
                    {activeTab === "symbols" && (
                        <SymbolPicker searchQuery={searchQuery} onToast={showToast} keysRef={tabKeysRef} />
                    )}
                    {activeTab === "gifs" && (
                        <GifPicker searchQuery={searchQuery} onToast={showToast} keysRef={tabKeysRef} />
                    )}
                    {activeTab === "snippets" && (
                        <SnippetPicker
                            searchQuery={searchQuery}
                            onToast={showToast}
                            initialContent={snippetInitContent}
                            onConsumeInitContent={consumeSnippetInit}
                            onConfirm={setConfirm}
                            keysRef={tabKeysRef}
                        />
                    )}
                    {activeTab === "colors" && <ColorPicker onToast={showToast} />}
                </div>

                {showPreview && activeTab === "clipboard" && (
                    <Suspense fallback={<aside className="preview-pane preview-empty"><div className="spinner" /></aside>}>
                        <PreviewPane
                            item={previewItem}
                            onPaste={handlePaste}
                            onToast={showToast}
                            onItemUpdate={handleItemUpdate}
                        />
                    </Suspense>
                )}
            </main>

            {passive && (
                <div className="passive-hint" role="status">
                    {t("overlay.passive_hint")}
                </div>
            )}

            <Footer
                count={filterType !== "all" ? filteredItems.length : undefined}
                total={activeTab === "clipboard" && connection.status === "ok" ? total : undefined}
                offline={offline}
                vimMode={vimMode}
                vimState={vimState}
                unknown={activeTab === "clipboard" && connection.status === "unknown"}
                showHints={activeTab === "clipboard" && listVisible && filteredItems.length > 0}
            />

            <div className="toast-region" aria-live="polite">
                {toast && (
                    <div key={toast.id} className={`toast toast-${toast.kind}`} role="status">
                        <Icon name={toast.kind === "error" ? "alert" : toast.kind === "info" ? "info" : "check"} />
                        <span>{toast.message}</span>
                    </div>
                )}
            </div>

            {showSettings && <SettingsPanel onClose={() => setShowSettings(false)} />}

            {confirm && (
                <ConfirmDialog
                    message={confirm.message}
                    confirmLabel={confirm.confirmLabel}
                    onConfirm={() => {
                        const run = confirm.onConfirm;
                        setConfirm(null);
                        run?.();
                    }}
                    onCancel={() => setConfirm(null)}
                />
            )}

            {ctxMenu && createPortal(
                <ContextMenu
                    item={ctxMenu.item}
                    x={ctxMenu.x}
                    y={ctxMenu.y}
                    onClose={closeCtxMenu}
                    onPin={handlePin}
                    onDelete={handleDelete}
                    onPaste={handlePaste}
                    onToast={showToast}
                    onShowQr={setQrText}
                    onItemUpdate={handleItemUpdate}
                    onSaveAsSnippet={(item) => {
                        setSnippetInitContent(item.preview_text || item.content || "");
                        changeTab("snippets");
                    }}
                />,
                document.body
            )}

            {qrText && <QrModal text={qrText} onClose={() => setQrText(null)} onToast={showToast} />}

            {showCheatSheet && <CheatSheet onClose={() => setShowCheatSheet(false)} />}
        </div>
    );
}

export default App;
