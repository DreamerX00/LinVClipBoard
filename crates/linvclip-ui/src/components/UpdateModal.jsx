import { useState, useEffect, useCallback } from "react";
import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { openExternal } from "../utils/openExternal.js";
import { useTranslation } from "../i18n/index.jsx";
import Modal from "./Modal.jsx";
import Icon from "./Icon.jsx";

/**
 * UpdateModal — shown when a new version is available.
 *
 * Flow: idle → downloading → ready_to_install → installing → installed / error
 *
 * Windows first tries the signed updater plugin (download + verify + passive
 * install + relaunch in one step, so it never reaches ready_to_install). If
 * the signed manifest is unavailable it falls back to the same path Linux
 * uses: download the release package, verify it against SHA256SUMS, then
 * hand it to the installer from ready_to_install.
 *
 * Props:
 *   updateInfo  – the UpdateInfo object from check_for_updates
 *   onClose     – callback to dismiss the modal
 */
function UpdateModal({ updateInfo, onClose }) {
    const { t } = useTranslation();
    // "idle" | "downloading" | "ready_to_install" | "installing" | "installed" | "error"
    const [stage, setStage] = useState("idle");
    const [progress, setProgress] = useState({ downloaded: 0, total: 0, percent: 0 });
    const [savedPath, setSavedPath] = useState("");
    const [errorMsg, setErrorMsg] = useState("");

    /* Listen to download-progress events from the Rust backend */
    useEffect(() => {
        let unlisten;
        (async () => {
            unlisten = await listen("download-progress", (event) => {
                setProgress(event.payload);
            });
        })();
        return () => { if (unlisten) unlisten(); };
    }, []);

    const isWindows = navigator.userAgent.includes("Windows");
    const canDownloadPackage = Boolean(updateInfo.download_url);

    const downloadPackage = useCallback(async () => {
        setStage("downloading");
        setProgress({ downloaded: 0, total: 0, percent: 0 });
        setErrorMsg("");
        try {
            const path = await invoke("download_update", {
                url: updateInfo.download_url,
                version: updateInfo.latest_version,
                checksumUrl: updateInfo.checksum_url || null,
            });
            setSavedPath(path);
            setStage("ready_to_install");
        } catch (err) {
            setErrorMsg(String(err));
            setStage("error");
        }
    }, [updateInfo]);

    const handleDownload = useCallback(async () => {
        if (isWindows) {
            // Backend emits download-progress during download, then the app
            // exits to run the installer — "installed" is only reached on
            // paths where the plugin returns instead of relaunching.
            setStage("downloading");
            setProgress({ downloaded: 0, total: 0, percent: 0 });
            setErrorMsg("");
            try {
                await invoke("install_update_via_plugin");
                setStage("installed");
            } catch (err) {
                const msg = String(err);
                // No signed manifest for this build → plain installer download.
                if (msg.startsWith("updater_unavailable") && canDownloadPackage) {
                    await downloadPackage();
                    return;
                }
                setErrorMsg(msg);
                setStage("error");
            }
            return;
        }
        await downloadPackage();
    }, [isWindows, canDownloadPackage, downloadPackage]);

    const handleInstall = useCallback(async () => {
        setStage("installing");
        setErrorMsg("");
        try {
            await invoke("install_update", { path: savedPath });
            setStage("installed");
        } catch (err) {
            const msg = String(err);
            if (msg.includes("auth_cancelled")) {
                setStage("ready_to_install");
            } else {
                setErrorMsg(msg);
                setStage("error");
            }
        }
    }, [savedPath]);

    const handleVisitGithub = useCallback(() => {
        openExternal(updateInfo.release_url);
    }, [updateInfo]);

    /* Format bytes for display */
    const fmtBytes = (b) => {
        if (b < 1024) return `${b} B`;
        if (b < 1048576) return `${(b / 1024).toFixed(1)} KB`;
        return `${(b / 1048576).toFixed(1)} MB`;
    };

    /**
     * Render simple Markdown-ish release notes using safe React elements.
     * Supports: ## headings, ### headings, - bullets, **bold**, `code`.
     * No dangerouslySetInnerHTML — immune to XSS from malicious release notes.
     */
    const renderNotes = (md) => {
        if (!md) return null;

        /** Parse inline markdown (bold + code) into React nodes. */
        const parseInline = (text) => {
            const parts = [];
            // Match **bold** and `code` spans
            const regex = /\*\*(.+?)\*\*|`(.+?)`/g;
            let lastIndex = 0;
            let match;
            while ((match = regex.exec(text)) !== null) {
                if (match.index > lastIndex) {
                    parts.push(text.slice(lastIndex, match.index));
                }
                if (match[1] !== undefined) {
                    parts.push(<b key={match.index}>{match[1]}</b>);
                } else if (match[2] !== undefined) {
                    parts.push(<code key={match.index}>{match[2]}</code>);
                }
                lastIndex = regex.lastIndex;
            }
            if (lastIndex < text.length) {
                parts.push(text.slice(lastIndex));
            }
            return parts.length > 0 ? parts : [text];
        };

        return md.split("\n").map((line, i) => {
            if (line.startsWith("### ")) return <h4 key={i}>{parseInline(line.slice(4))}</h4>;
            if (line.startsWith("## ")) return <h3 key={i}>{parseInline(line.slice(3))}</h3>;
            if (line.startsWith("- ")) return <li key={i}>{parseInline(line.slice(2))}</li>;
            if (!line.trim()) return <div key={i} className="update-notes-spacer" />;
            return <p key={i}>{parseInline(line)}</p>;
        });
    };

    /* ── Ready-to-install / installing / installed ── */
    if (stage === "ready_to_install" || stage === "installing" || stage === "installed") {
        return (
            <Modal
                className="update-modal update-install-modal"
                label={t("update.title")}
                onClose={onClose}
                closeOnBackdrop={false}
                closeOnEscape={stage !== "installing"}
            >
                {stage === "ready_to_install" && (
                    <>
                        <div className="update-install-header">
                            <Icon name="package" className="update-hero-icon" />
                            <h2 className="modal-title" data-tauri-drag-region>{t("update.ready_to_install")}</h2>
                        </div>
                        <div className="update-install-body">
                            <p className="update-install-file">
                                <span>{savedPath.split(/[\\/]/).pop()}</span>
                                {progress.total > 0 && (
                                    <span className="update-install-size"> ({fmtBytes(progress.total)})</span>
                                )}
                            </p>
                            <p className="update-install-desc">{t("update.install_desc")}</p>
                        </div>
                        <div className="modal-actions modal-actions-stack">
                            <button type="button" className="btn btn-primary" onClick={handleInstall} data-autofocus>
                                <Icon name="rocket" /> {t("update.install_now")}
                            </button>
                            <button type="button" className="btn" onClick={handleVisitGithub}>
                                <Icon name="external" /> {t("update.visit_github")}
                            </button>
                            <button type="button" className="btn btn-ghost" onClick={onClose}>
                                {t("update.install_later")}
                            </button>
                        </div>
                    </>
                )}

                {stage === "installing" && (
                    <>
                        <div className="update-install-header">
                            <div className="spinner" />
                            <h2 className="modal-title" data-tauri-drag-region>{t("update.installing")}</h2>
                        </div>
                        <div className="update-install-body">
                            <p className="update-install-desc">{t("update.installing_desc")}</p>
                            <p className="update-install-hint">{t("update.installing_restart_hint")}</p>
                        </div>
                    </>
                )}

                {stage === "installed" && (
                    <>
                        <div className="update-install-header">
                            <Icon name="check" className="update-hero-icon update-hero-success" />
                            <h2 className="modal-title" data-tauri-drag-region>{t("update.installed")}</h2>
                        </div>
                        <div className="update-install-body">
                            <p className="update-install-desc">{t("update.installed_desc")}</p>
                        </div>
                        <div className="modal-actions">
                            <button type="button" className="btn btn-primary" onClick={onClose} data-autofocus>
                                {t("update.close")}
                            </button>
                        </div>
                    </>
                )}
            </Modal>
        );
    }

    /* ── Main modal (idle / downloading / error) ── */
    return (
        <Modal
            className="update-modal"
            label={t("update.title")}
            onClose={onClose}
            closeOnBackdrop={stage !== "downloading"}
            closeOnEscape={stage !== "downloading"}
        >
            <div className="modal-header" data-tauri-drag-region>
                <Icon name="rocket" className="update-hero-icon" />
                <div className="update-modal-heading" data-tauri-drag-region>
                    <h2 className="modal-title" data-tauri-drag-region>{t("update.title")}</h2>
                    <span className="update-modal-version">
                        v{updateInfo.current_version} → v{updateInfo.latest_version}
                    </span>
                </div>
            </div>

            <div className="update-notes scroll-area">
                {renderNotes(updateInfo.release_notes)}
            </div>

            {stage === "downloading" && (
                <div className="update-progress-section">
                    <div
                        className="progress-track"
                        role="progressbar"
                        aria-valuemin={0}
                        aria-valuemax={100}
                        aria-valuenow={Math.round(progress.percent)}
                    >
                        <div className="progress-fill" style={{ width: `${progress.percent}%` }} />
                    </div>
                    <div className="update-progress-text">
                        {fmtBytes(progress.downloaded)} / {progress.total > 0 ? fmtBytes(progress.total) : "…"}{" "}
                        <span className="update-progress-pct">{progress.percent.toFixed(0)}%</span>
                    </div>
                </div>
            )}

            {stage === "error" && (
                <div className="inline-error" role="alert">
                    <Icon name="alert" /> <span>{errorMsg}</span>
                </div>
            )}

            <div className="modal-actions modal-actions-stack">
                {stage === "idle" && (
                    <>
                        <button
                            type="button"
                            className="btn btn-primary"
                            onClick={handleDownload}
                            disabled={!isWindows && !updateInfo.download_url}
                            data-autofocus
                        >
                            <Icon name="download" /> {t("update.download_now")}
                        </button>
                        <button type="button" className="btn" onClick={handleVisitGithub}>
                            <Icon name="external" /> {t("update.visit_github")}
                        </button>
                        <button type="button" className="btn btn-ghost" onClick={onClose}>
                            {t("update.cancel")}
                        </button>
                    </>
                )}
                {stage === "downloading" && (
                    <button type="button" className="btn btn-ghost" disabled>
                        {t("update.downloading")}
                    </button>
                )}
                {stage === "error" && (
                    <>
                        <button type="button" className="btn btn-primary" onClick={handleDownload}>
                            <Icon name="refresh" /> {t("update.retry")}
                        </button>
                        <button type="button" className="btn btn-ghost" onClick={onClose}>
                            {t("update.close")}
                        </button>
                    </>
                )}
            </div>
        </Modal>
    );
}

export default UpdateModal;
