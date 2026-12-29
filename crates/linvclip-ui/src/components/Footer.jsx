import { useTranslation } from "../i18n/index.jsx";

/**
 * Status line: item count and connection state on the left, key hints on the
 * right. Fixed height, so nothing above it moves when its content changes.
 */
function Footer({ count, total, offline, unknown, vimMode, vimState, showHints }) {
    const { t } = useTranslation();

    return (
        <footer className="app-footer" role="contentinfo">
            <div className="footer-status">
                {(offline || typeof total === "number" || unknown) && <span className={`status-dot${offline ? " status-dot-off" : unknown ? " status-dot-unknown" : ""}`} aria-hidden="true" />}
                {offline ? (
                    <span className="footer-text">{t("daemon.offline_short")}</span>
                ) : (
                    typeof total === "number" && (
                        <span className="footer-text">
                            {typeof count === "number" ? `${count} / ${total}` : total} {t("status.items")}
                        </span>
                    )
                )}
                {vimMode && (
                    <span className={`vim-mode-indicator vim-mode-${vimState}`}>
                        {vimState === "insert" ? t("vim.insert_mode") : t("vim.normal_mode")}
                    </span>
                )}
            </div>
            {showHints ? (
                <div className="footer-hints" aria-hidden="true">
                    <span><kbd>↑</kbd><kbd>↓</kbd> {t("status.nav_hint")}</span>
                    <span><kbd>↵</kbd> {t("status.paste_hint")}</span>
                    <span><kbd>Esc</kbd> {t("status.close_hint")}</span>
                </div>
            ) : (
                <span className="footer-text footer-brand">{t("app.footer")}</span>
            )}
        </footer>
    );
}

export default Footer;
