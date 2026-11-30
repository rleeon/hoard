/**
 * The tray's "Back up everything now": "Back up now" on every save the service
 * watches, the same as Decky's button and `hoard sync backup --all`.
 *
 * The tray item opens no window: the service answers it with a notification and
 * `followTrayBackup` is all an already open window adds, the failures. The window
 * only runs it itself (`backUpEverything`) when the service could not: an older
 * one, none at all, or no saves; then the toasts say what happened.
 *
 * Failures are a save the service turned down, or one of these backups failing
 * afterwards (see `utils/backupWatch.ts`). Live activity shows everything else.
 */
import { get } from "svelte/store";
import { _ as i18n } from "svelte-i18n";

import * as api from "../api";
import { failureMessage, watchForFailures } from "../utils/backupWatch";
import { activity } from "./agent";
import { toastError, toastInfo } from "./toasts";

let stopWatching: (() => void) | null = null;

const errorText = (e: unknown) => (typeof e === "string" ? e : (e as Error).message);

export async function backUpEverything(): Promise<void> {
  const $_ = get(i18n);
  let items: api.BackupAllItem[];
  try {
    items = await api.backupAll();
  } catch (e) {
    toastError($_("tray.backup_all_error", { values: { error: errorText(e) } }));
    return;
  }
  if (items.length === 0) {
    toastInfo($_("tray.backup_all_none"));
    return;
  }
  const asked = items.filter((i) => i.error == null).length;
  if (asked > 0) {
    toastInfo($_("tray.backup_all_started", { values: { count: asked } }));
  }
  followTrayBackup(items);
}

/** The bad news of one press, for a window that is open while it runs. */
export function followTrayBackup(items: api.BackupAllItem[]): void {
  const refused = items
    .filter((i) => i.error != null)
    .map((i) => ({ name: i.display_name, error: i.error ?? "" }));
  if (refused.length > 0) toastError(failureMessage(get(i18n), refused));

  // A second press starts over: the first one's saves are in this one too.
  stopWatching?.();
  const asked = items.filter((i) => i.error == null);
  stopWatching =
    asked.length > 0
      ? watchForFailures(activity, asked, (failures) =>
          toastError(failureMessage(get(i18n), failures)),
        )
      : null;
}
