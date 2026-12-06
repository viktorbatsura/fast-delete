import type { DriveInfo } from "../../api/types";
import { DriveIcon, DropIcon, RefreshIcon } from "../common/Icons";
import { formatBytes } from "../../utils/format";
import styles from "./Sidebar.module.css";

interface SidebarProps {
  drives: DriveInfo[];
  currentPath: string | null;
  refreshing: boolean;
  elevated: boolean;
  onOpen: (path: string) => void;
  onRefresh: () => void;
}

function driveMeta(drive: DriveInfo): string {
  if (drive.totalBytes === null || drive.freeBytes === null) {
    return drive.kind === "network" ? "Network drive" : drive.kind === "optical" ? "Optical drive" : "Unavailable";
  }
  return `${formatBytes(drive.freeBytes)} free of ${formatBytes(drive.totalBytes)}`;
}

export function Sidebar({ drives, currentPath, refreshing, elevated, onOpen, onRefresh }: SidebarProps) {
  const currentLetter = currentPath?.[0]?.toUpperCase();

  return (
    <nav className={styles.sidebar} aria-label="Drives">
      <div className={styles.headingRow}>
        <span className={styles.heading}>Drives</span>
        <button
          className={`${styles.refresh} press`}
          aria-label="Refresh drives and folder (F5)"
          title="Refresh (F5)"
          data-refreshing={refreshing}
          onClick={onRefresh}
        >
          <RefreshIcon />
        </button>
      </div>
      {drives.map((drive) => {
        const selected = drive.letter === currentLetter;
        const used =
          drive.totalBytes && drive.freeBytes !== null ? 1 - drive.freeBytes / drive.totalBytes : null;
        return (
          <button
            key={drive.letter}
            className={`${styles.drive} press`}
            data-selected={selected}
            aria-current={selected ? "location" : undefined}
            onClick={() => onOpen(drive.path)}
          >
            <span className={styles.indicator} aria-hidden="true" />
            <DriveIcon className={styles.icon} />
            <span className={styles.body}>
              <span className={styles.title}>
                {drive.letter}:&nbsp; {drive.label ?? "Local Disk"}
              </span>
              {used !== null && (
                <span className={styles.track} aria-hidden="true">
                  <span className={styles.used} style={{ width: `${Math.round(used * 100)}%` }} />
                </span>
              )}
              <span className={styles.meta}>{driveMeta(drive)}</span>
            </span>
          </button>
        );
      })}
      <div className={styles.spacer} />
      <div className={styles.dropHint}>
        <DropIcon />
        {/* Windows blocks drag and drop from a normal Explorer window into an elevated app (UIPI). */}
        <span>
          {elevated
            ? "Running as administrator: Windows blocks drag and drop from Explorer. Use the folder list or the path field."
            : "Drop folders from Explorer anywhere in this window to queue them."}
        </span>
      </div>
    </nav>
  );
}
