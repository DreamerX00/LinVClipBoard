import { useTranslation } from "../i18n/index.jsx";
import Icon from "./Icon.jsx";

/** Placeholder rows shown while the first page is loading. */
export function ListSkeleton({ rows = 7 }) {
    const { t } = useTranslation();
    return (
        <div className="list-skeleton" role="status" aria-label={t("common.loading")}>
            {Array.from({ length: rows }, (_, i) => (
                <div key={i} className="skeleton-row">
                    <span className="skeleton skeleton-icon" />
                    <span className="skeleton-lines">
                        <span className="skeleton skeleton-line" style={{ width: `${88 - (i % 4) * 14}%` }} />
                        <span className="skeleton skeleton-line skeleton-line-short" style={{ width: `${46 - (i % 3) * 9}%` }} />
                    </span>
                </div>
            ))}
        </div>
    );
}

/**
 * Centered message for a list that has nothing to show, with optional
 * actions. `tone` picks the icon colour ("muted" | "warning").
 */
export function EmptyState({ icon, title, detail, tone = "muted", children }) {
    return (
        <div className={`empty-state empty-state-${tone}`} role="status">
            <span className="empty-icon"><Icon name={icon} /></span>
            <p className="empty-title">{title}</p>
            {detail && <p className="empty-sub">{detail}</p>}
            {children && <div className="empty-actions">{children}</div>}
        </div>
    );
}

/**
 * The clipboard daemon cannot be reached. Distinct from an empty history:
 * says what is wrong, offers to start the daemon, and retries on its own.
 */
export function DaemonOffline({ message, starting, onStart, onRetry }) {
    const { t } = useTranslation();
    return (
        <div className="empty-state empty-state-warning" role="alert">
            <span className="empty-icon"><Icon name="offline" /></span>
            <p className="empty-title">{t("daemon.offline_title")}</p>
            <p className="empty-sub">{t("daemon.offline_desc")}</p>
            <div className="empty-actions">
                <button type="button" className="btn btn-primary" onClick={onStart} disabled={starting}>
                    {starting ? <span className="spinner spinner-sm" /> : <Icon name="play" />}
                    {starting ? t("daemon.starting") : t("daemon.start")}
                </button>
                <button type="button" className="btn" onClick={onRetry} disabled={starting}>
                    <Icon name="refresh" /> {t("daemon.retry")}
                </button>
            </div>
            {message && <p className="empty-detail" title={message}>{message}</p>}
            <p className="empty-hint">{t("daemon.auto_retry")}</p>
        </div>
    );
}
