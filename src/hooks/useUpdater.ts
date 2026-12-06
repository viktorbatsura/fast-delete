import { useCallback, useEffect, useRef, useState } from "react";
import { check, type Update } from "@tauri-apps/plugin-updater";
import { relaunch } from "@tauri-apps/plugin-process";
import { logDev } from "../utils/format";

export type UpdaterState =
  | { status: "idle" }
  | { status: "checking" }
  | { status: "upToDate" }
  | { status: "available"; version: string; notes: string }
  | { status: "downloading"; version: string; notes: string; downloaded: number; total: number | null }
  | { status: "error"; message: string };

/** The first check waits a little so it does not compete with loading the drives and the folder. */
const STARTUP_DELAY_MS = 3000;

export function useUpdater() {
  const [state, setState] = useState<UpdaterState>({ status: "idle" });
  // The Update object holds a native resource; it lives outside React state.
  const pending = useRef<Update | null>(null);

  const checkForUpdates = useCallback(async (silent: boolean) => {
    setState({ status: "checking" });
    try {
      const update = await check();
      pending.current = update;
      setState(
        update
          ? { status: "available", version: update.version, notes: update.body?.trim() ?? "" }
          : { status: silent ? "idle" : "upToDate" },
      );
    } catch (error) {
      logDev(error);
      // An offline start or a missing release must not bother the user; a manual check reports it.
      setState(silent ? { status: "idle" } : { status: "error", message: String(error) });
    }
  }, []);

  useEffect(() => {
    const timer = window.setTimeout(() => checkForUpdates(true), STARTUP_DELAY_MS);
    return () => window.clearTimeout(timer);
  }, [checkForUpdates]);

  const install = useCallback(async () => {
    const update = pending.current;
    if (!update) return;

    let downloaded = 0;
    let total: number | null = null;
    const base = { version: update.version, notes: update.body?.trim() ?? "" };
    setState({ status: "downloading", ...base, downloaded, total });

    try {
      await update.downloadAndInstall((event) => {
        if (event.event === "Started") {
          total = event.data.contentLength ?? null;
        } else if (event.event === "Progress") {
          downloaded += event.data.chunkLength;
        }
        setState({ status: "downloading", ...base, downloaded, total });
      });
      // On Windows the installer closes the app itself; this only runs where it does not.
      await relaunch();
    } catch (error) {
      logDev(error);
      setState({ status: "error", message: String(error) });
    }
  }, []);

  return { state, checkForUpdates, install };
}
