import { openUrl } from "@tauri-apps/plugin-opener";
import { logDev } from "../utils/format";

const REPOSITORY = "https://github.com/viktorbatsura/fast-delete";

export const releasePageUrl = (version: string) => `${REPOSITORY}/releases/tag/v${version}`;

/** Opens a link in the default browser; a failure must never break the UI. */
export function openExternal(url: string): void {
  openUrl(url).catch(logDev);
}
