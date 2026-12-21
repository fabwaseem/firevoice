/** App updates (Tauri only; see src-tauri/src/updater.rs). Optional: the user decides when to download and when to
 * install; nothing here blocks the app. */
import { inTauri } from "./backend";

export type { UpdateCheck } from "./bindings/UpdateCheck";
export type { UpdateStatus } from "./bindings/UpdateStatus";
import type { UpdateCheck } from "./bindings/UpdateCheck";
import type { UpdateStatus } from "./bindings/UpdateStatus";
import { invoke, listen } from "./ipc";

/** Where people can download FireVoice by hand if updating in the app keeps failing. */
export const RELEASES_PAGE = "https://github.com/fabwaseem/firevoice/releases/latest";

export const updates = {
  check: (): Promise<UpdateCheck> =>
    inTauri() ? invoke<UpdateCheck>("update_check") : Promise.resolve({ status: "skipped", current: "", version: null, notes: null, date: null, reason: null }),
  /** Start the download in the background (returns at once; progress comes as events). */
  download: () => invoke<void>("update_download"),
  status: () => invoke<UpdateStatus>("update_status"),
  /** Install the downloaded update: the app closes and the new version starts, so this rarely returns. */
  install: () => invoke<void>("update_install"),
  onProgress: (cb: (s: UpdateStatus) => void) => listen("update-progress", cb),
};
