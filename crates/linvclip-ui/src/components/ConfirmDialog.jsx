import { useRef } from "react";
import { useTranslation } from "../i18n/index.jsx";
import Modal from "./Modal.jsx";
import Icon from "./Icon.jsx";

function ConfirmDialog({ message, confirmLabel, onConfirm, onCancel }) {
    const { t } = useTranslation();
    // Focus Cancel so an accidental Enter never confirms a destructive action.
    const cancelRef = useRef(null);

    return (
        <Modal
            role="alertdialog"
            className="confirm-dialog"
            label={t("confirm.title")}
            describedBy="confirm-msg"
            onClose={onCancel}
            initialFocus={cancelRef}
        >
            <div className="confirm-body">
                <Icon name="alert" className="confirm-icon" />
                <p id="confirm-msg" className="confirm-message">{message}</p>
            </div>
            <div className="modal-actions">
                <button ref={cancelRef} type="button" className="btn" onClick={onCancel}>
                    {t("confirm.cancel")}
                </button>
                <button type="button" className="btn btn-danger" onClick={onConfirm}>
                    {confirmLabel || t("confirm.confirm")}
                </button>
            </div>
        </Modal>
    );
}

export default ConfirmDialog;
