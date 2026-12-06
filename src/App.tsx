import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import { backend } from "./api/backend";
import { ConfirmDialog } from "./components/ConfirmDialog/ConfirmDialog";
import { DropOverlay, Toasts } from "./components/Feedback/Feedback";
import { Navigator } from "./components/Navigator/Navigator";
import { QueuePanel } from "./components/Queue/QueuePanel";
import { Sidebar } from "./components/Sidebar/Sidebar";
import { TitleBar } from "./components/TitleBar/TitleBar";
import { UpdateDialog } from "./components/Update/UpdateDialog";
import { useDragDrop } from "./hooks/useDragDrop";
import { useNavigator } from "./hooks/useNavigator";
import { useQueue, type ActionError } from "./hooks/useQueue";
import { useSettings } from "./hooks/useSettings";
import { useTheme } from "./hooks/useTheme";
import { useToasts } from "./hooks/useToasts";
import { useUpdater, type UpdaterState } from "./hooks/useUpdater";
import { isRunnable } from "./queue/queueModel";
import { logDev, pathName } from "./utils/format";
import styles from "./App.module.css";

const FALLBACK_THREADS = 16;
const DRIVE_POLL_MS = 2000;

const LAST_VERSION_KEY = "fast-delete.lastVersion";

/** Stores the running version; returns true when it differs from the one seen on the previous start. */
function rememberVersion(version: string): boolean {
  try {
    const previous = localStorage.getItem(LAST_VERSION_KEY);
    localStorage.setItem(LAST_VERSION_KEY, version);
    return previous !== null && previous !== version;
  } catch {
    return false;
  }
}

function updateText(state: UpdaterState): string | null {
  switch (state.status) {
    case "upToDate":
      return "You're up to date.";
    case "available":
      return `Version ${state.version} is available.`;
    case "error":
      return "Could not check for updates. Check your internet connection.";
    default:
      return null;
  }
}

export default function App() {
  const { settings, update } = useSettings();
  useTheme(settings.theme);

  const nav = useNavigator();
  const queue = useQueue();
  const toasts = useToasts();
  const updater = useUpdater();
  const [confirmOpen, setConfirmOpen] = useState(false);
  const [updateOpen, setUpdateOpen] = useState(false);
  const [defaultThreads, setDefaultThreads] = useState(FALLBACK_THREADS);
  const [appVersion, setAppVersion] = useState("");
  const [isElevated, setIsElevated] = useState(false);
  const { push } = toasts;

  useEffect(() => {
    backend
      .systemInfo()
      .then((info) => {
        setDefaultThreads(info.defaultThreads);
        setAppVersion(info.appVersion);
        setIsElevated(info.isElevated);
        if (rememberVersion(info.appVersion)) {
          push(`Updated to version ${info.appVersion}`, "success", "See what's new on the Releases page on GitHub.");
        }
      })
      .catch(logDev);
  }, [push]);

  const queuedPaths = useMemo(
    () => new Set(queue.snapshot.items.map((item) => item.path.toLowerCase())),
    [queue.snapshot.items],
  );
  const isQueued = useCallback((path: string) => queuedPaths.has(path.toLowerCase()), [queuedPaths]);

  const report = useCallback(
    (error: ActionError) => {
      if (error) push("Action failed", "error", error);
    },
    [push],
  );

  const { add } = queue;
  const addPaths = useCallback(
    async (paths: string[]) => {
      const result = await add(paths);
      if (result === null) return;
      if (typeof result === "string") {
        push("Could not add to the queue", "error", result);
        return;
      }
      for (const rejection of result.rejected) {
        push(pathName(rejection.path), "warning", rejection.reason);
      }
    },
    [add, push],
  );

  const dragging = useDragDrop(addPaths);

  // After a run the free space changed and deleted folders are gone: refresh what is on screen.
  const { refreshDrives, open, path, refresh } = nav;
  const running = queue.snapshot.running;
  const wasRunning = useRef(false);
  useEffect(() => {
    if (wasRunning.current && !running) {
      refreshDrives();
      if (path) open(path, true);
    }
    wasRunning.current = running;
  }, [running, refreshDrives, open, path]);

  // While deleting, free space grows: update the drive bars live.
  useEffect(() => {
    if (!running) return;
    const timer = window.setInterval(refreshDrives, DRIVE_POLL_MS);
    return () => window.clearInterval(timer);
  }, [running, refreshDrives]);

  // Returning from Explorer or another app: something may have changed on disk.
  useEffect(() => {
    const onFocus = () => refreshDrives();
    window.addEventListener("focus", onFocus);
    return () => window.removeEventListener("focus", onFocus);
  }, [refreshDrives]);

  // F5 refreshes the app instead of reloading the web page.
  useEffect(() => {
    const onKey = (event: KeyboardEvent) => {
      if (event.key !== "F5") return;
      event.preventDefault();
      refresh();
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, [refresh]);

  const runnable = queue.snapshot.items.filter(isRunnable);
  const updateDialogState =
    updater.state.status === "available" || updater.state.status === "downloading" ? updater.state : null;

  // On success this window closes and the elevated instance takes over with the same folders queued.
  const restartAsAdmin = (paths: string[]) => {
    backend.restartAsAdmin(paths).catch((error) => push("Not restarted", "warning", String(error)));
  };

  const startDelete = () => {
    setConfirmOpen(false);
    queue.start("delete", settings.threads).then(report);
  };

  return (
    <div className={styles.app}>
      <TitleBar
        elevated={isElevated}
        updateVersion={updateDialogState ? updateDialogState.version : undefined}
        onUpdateClick={() => setUpdateOpen(true)}
      />
      <div className={styles.body}>
        <Sidebar
          drives={nav.drives}
          currentPath={nav.path}
          refreshing={nav.refreshing}
          elevated={isElevated}
          onOpen={(drivePath) => nav.open(drivePath)}
          onRefresh={refresh}
        />
        <main className={styles.main}>
          <Navigator
            path={nav.path}
            listing={nav.listing}
            error={nav.error}
            loading={nav.loading}
            isQueued={isQueued}
            busy={queue.snapshot.running}
            onOpen={nav.open}
            onUp={nav.up}
            onAdd={addPaths}
          />
          <QueuePanel
            snapshot={queue.snapshot}
            progress={queue.progress}
            runIds={queue.runIds}
            settings={settings}
            defaultThreads={defaultThreads}
            about={{
              version: appVersion,
              updateText: updateText(updater.state),
              checking: updater.state.status === "checking",
              onCheck: () => updater.checkForUpdates(false),
            }}
            canElevate={!isElevated}
            onRestartAsAdmin={restartAsAdmin}
            onSettingsChange={update}
            onRemove={(id) => queue.remove(id).then(report)}
            onKeepRootChange={(id, keep) => queue.setKeepRoot(id, keep).then(report)}
            onClearFinished={() => queue.clearFinished().then(report)}
            onScan={() => queue.start("scan", settings.threads).then(report)}
            onDelete={() => setConfirmOpen(true)}
            onStop={() => queue.cancel().then(report)}
          />
        </main>
      </div>

      {confirmOpen && runnable.length > 0 && (
        <ConfirmDialog items={runnable} onConfirm={startDelete} onCancel={() => setConfirmOpen(false)} />
      )}
      {updateOpen && updateDialogState && (
        <UpdateDialog
          state={updateDialogState}
          currentVersion={appVersion}
          blocked={running}
          onInstall={updater.install}
          onClose={() => setUpdateOpen(false)}
        />
      )}
      <DropOverlay visible={dragging} />
      <Toasts toasts={toasts.toasts} onDismiss={toasts.dismiss} />
    </div>
  );
}
