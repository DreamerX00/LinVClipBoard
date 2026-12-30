import { useEffect, useRef } from "react";
import { useModalLayer, usePinOverlay } from "../utils/overlayStore.js";
import { announceDrag } from "../utils/windowDrag.js";

const FOCUSABLE = 'button:not([disabled]), [href], input:not([disabled]), select:not([disabled]), textarea:not([disabled]), [tabindex]:not([tabindex="-1"])';

/**
 * Shared dialog shell: dimmed backdrop, Escape / backdrop click to close,
 * focus moved in on open, kept inside while open and restored on close.
 *
 * While mounted it registers as an open layer (the global key handler stands
 * down) and, unless `persistent` is false, asks the backend not to auto-hide
 * the overlay window when it loses focus.
 *
 * Dialog headers carry `data-tauri-drag-region`, so the window can be moved
 * while a dialog (notably the full-window Settings panel) covers the main
 * header.
 */
function Modal({
    onClose,
    label,
    labelledBy,
    describedBy,
    role = "dialog",
    className = "",
    overlayClassName = "",
    persistent = true,
    closeOnBackdrop = true,
    closeOnEscape = true,
    initialFocus,
    children,
}) {
    const dialogRef = useRef(null);
    const isTop = useModalLayer(true);
    usePinOverlay(persistent);

    const onCloseRef = useRef(onClose);
    useEffect(() => { onCloseRef.current = onClose; }, [onClose]);

    useEffect(() => {
        const previous = document.activeElement;
        const dialog = dialogRef.current;
        const target = initialFocus?.current || dialog?.querySelector("[data-autofocus]") || dialog;
        target?.focus?.({ preventScroll: true });
        return () => {
            if (previous && document.contains(previous)) previous.focus?.({ preventScroll: true });
        };
    }, [initialFocus]);

    useEffect(() => {
        const handler = (e) => {
            if (!isTop()) return;
            if (e.key === "Escape" && closeOnEscape) {
                e.preventDefault();
                e.stopPropagation();
                onCloseRef.current?.();
                return;
            }
            if (e.key !== "Tab" || e.ctrlKey) return;
            const dialog = dialogRef.current;
            if (!dialog) return;
            const nodes = [...dialog.querySelectorAll(FOCUSABLE)].filter((n) => n.offsetParent !== null || n === document.activeElement);
            if (nodes.length === 0) {
                e.preventDefault();
                return;
            }
            const first = nodes[0];
            const last = nodes[nodes.length - 1];
            const active = document.activeElement;
            if (!dialog.contains(active)) {
                e.preventDefault();
                first.focus();
            } else if (e.shiftKey && (active === first || active === dialog)) {
                e.preventDefault();
                last.focus();
            } else if (!e.shiftKey && active === last) {
                e.preventDefault();
                first.focus();
            }
        };
        document.addEventListener("keydown", handler, true);
        return () => document.removeEventListener("keydown", handler, true);
    }, [isTop, closeOnEscape]);

    return (
        <div
            className={`modal-overlay${overlayClassName ? " " + overlayClassName : ""}`}
            onMouseDown={(e) => {
                if (closeOnBackdrop && e.target === e.currentTarget) onClose?.();
            }}
        >
            <div
                ref={dialogRef}
                className={`modal${className ? " " + className : ""}`}
                role={role}
                aria-modal="true"
                aria-label={label}
                aria-labelledby={labelledBy}
                aria-describedby={describedBy}
                tabIndex={-1}
                onMouseDown={announceDrag}
            >
                {children}
            </div>
        </div>
    );
}

export default Modal;
