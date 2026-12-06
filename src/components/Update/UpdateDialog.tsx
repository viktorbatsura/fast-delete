import { useEffect, useId } from "react";
import type { UpdaterState } from "../../hooks/useUpdater";
import { formatBytes } from "../../utils/format";
import styles from "./UpdateDialog.module.css";

interface UpdateDialogProps {
  state: Extract<UpdaterState, { status: "available" | "downloading" }>;
  currentVersion: string;
  /** Installing closes the app, so it must wait until the queue is idle. */
  blocked: boolean;
  onInstall: () => void;
  onClose: () => void;
}

export function UpdateDialog({ state, currentVersion, blocked, onInstall, onClose }: UpdateDialogProps) {
  const titleId = useId();
  const downloading = state.status === "downloading";
  const progress =
    state.status === "downloading" && state.total ? Math.min(1, state.downloaded / state.total) : null;

  useEffect(() => {
    const onKey = (event: KeyboardEvent) => {
      if (event.key === "Escape" && !downloading) onClose();
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, [downloading, onClose]);

  return (
    <div
      className={`${styles.scrim} fade-in`}
      onMouseDown={(e) => e.target === e.currentTarget && !downloading && onClose()}
    >
      <div className={`${styles.dialog} pop`} role="dialog" aria-modal="true" aria-labelledby={titleId}>
        <div className={styles.body}>
          <h2 id={titleId} className={styles.title}>
            Fast Delete {state.version} is available
          </h2>
          <p className={styles.text}>
            You have version {currentVersion}. The update installs in a few seconds and restarts the app.
          </p>
          {state.notes && <div className={styles.notes}>{state.notes}</div>}
          {downloading && (
            <div className={styles.progress} aria-live="polite">
              <div className={styles.track} data-indeterminate={progress === null}>
                <div className={styles.fill} style={{ width: progress === null ? undefined : `${progress * 100}%` }} />
              </div>
              <span className="tabular">
                {state.status === "downloading" && state.total
                  ? `${formatBytes(state.downloaded)} of ${formatBytes(state.total)}`
                  : "Downloading…"}
              </span>
            </div>
          )}
          {blocked && !downloading && (
            <p className={styles.warning}>Deletion is running. Update after it finishes or stop it first.</p>
          )}
        </div>
        <div className={styles.footer}>
          <button className={`${styles.secondary} press`} onClick={onClose} disabled={downloading}>
            Later
          </button>
          <button className={`${styles.primary} press`} onClick={onInstall} disabled={downloading || blocked}>
            {downloading ? "Updating…" : "Update and restart"}
          </button>
        </div>
      </div>
    </div>
  );
}
