import type { Toast } from "../../hooks/useToasts";
import { CloseIcon, DropIcon, ErrorIcon, SuccessIcon, WarningIcon } from "../common/Icons";
import styles from "./Feedback.module.css";

const TOAST_ICONS = { success: SuccessIcon, warning: WarningIcon, error: ErrorIcon };

export function Toasts({ toasts, onDismiss }: { toasts: Toast[]; onDismiss: (id: number) => void }) {
  return (
    <div className={styles.toasts} role="status" aria-live="polite">
      {toasts.map((toast) => {
        const Icon = TOAST_ICONS[toast.tone];
        return (
          <div key={toast.id} className={`${styles.toast} rise`}>
            <Icon />
            <div className={styles.toastBody}>
              <div className={styles.toastTitle}>{toast.title}</div>
              {toast.detail && <div className={styles.toastDetail}>{toast.detail}</div>}
            </div>
            <button className={`${styles.toastClose} press`} aria-label="Dismiss" onClick={() => onDismiss(toast.id)}>
              <CloseIcon />
            </button>
          </div>
        );
      })}
    </div>
  );
}

export function DropOverlay({ visible }: { visible: boolean }) {
  if (!visible) return null;
  return (
    <div className={`${styles.dropOverlay} fade-in`} aria-hidden="true">
      <div className={styles.dropCard}>
        <DropIcon size={28} />
        Drop to add to the queue
      </div>
    </div>
  );
}
