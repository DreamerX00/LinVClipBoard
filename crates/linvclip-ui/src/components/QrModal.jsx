import { useState, useEffect } from "react";
import { invoke } from "@tauri-apps/api/core";
import { useTranslation } from "../i18n/index.jsx";
import Modal from "./Modal.jsx";
import Icon from "./Icon.jsx";

/**
 * Modal displaying a generated QR code for clipboard text.
 */
function QrModal({ text, onClose, onToast }) {
    const { t } = useTranslation();
    const [qrDataUrl, setQrDataUrl] = useState(null);
    const [loading, setLoading] = useState(true);
    const [error, setError] = useState(null);

    useEffect(() => {
        let cancelled = false;
        (async () => {
            try {
                const dataUrl = await invoke("generate_qr_code", { text });
                if (!cancelled) setQrDataUrl(dataUrl);
            } catch (e) {
                if (!cancelled) setError(String(e));
            } finally {
                if (!cancelled) setLoading(false);
            }
        })();
        return () => { cancelled = true; };
    }, [text]);

    const handleCopy = async () => {
        if (!text) return;
        try {
            // Copy the original text (the user expects the content, not the QR image)
            await invoke("paste_raw_text", { text });
            onToast(t("clipboard.copied"), "success");
        } catch {
            onToast(t("clipboard.copy_failed"), "error");
        }
    };

    return (
        <Modal className="qr-modal" label={t("context.qr_code")} onClose={onClose}>
            <div className="modal-header" data-tauri-drag-region>
                <Icon name="qr" />
                <h2 className="modal-title" data-tauri-drag-region>{t("context.qr_code")}</h2>
                <button type="button" className="icon-btn" onClick={onClose} aria-label={t("update.close")}>
                    <Icon name="x" />
                </button>
            </div>
            <div className="qr-modal-body">
                {loading && <div className="spinner" role="status" aria-label={t("common.loading")} />}
                {error && <div className="inline-error" role="alert">{error}</div>}
                {qrDataUrl && (
                    <>
                        <img src={qrDataUrl} alt={t("context.qr_code")} className="qr-image" />
                        <p className="qr-text-preview">{text}</p>
                    </>
                )}
            </div>
            <div className="modal-actions">
                <button type="button" className="btn" onClick={onClose}>
                    {t("update.close")}
                </button>
                {qrDataUrl && (
                    <button type="button" className="btn btn-primary" onClick={handleCopy} data-autofocus>
                        <Icon name="copy" /> {t("context.copy")}
                    </button>
                )}
            </div>
        </Modal>
    );
}

export default QrModal;
