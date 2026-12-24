import { get } from "svelte/store";
import { _ } from "svelte-i18n";
import * as api from "../../lib/api";
import { changePrefs, updatePrefs } from "../../lib/stores/prefs";
import { toastError, toastSuccess } from "../../lib/stores/toasts";

/** Rows the service owns: the CLI and the Decky plugin move them too, so they
 *  go to it one by one instead of through the whole-file save. */
const NOTIFICATION_SWITCHES: Partial<Record<keyof api.Prefs, api.NotificationSwitch>> = {
  notify_on_success: "backup_success",
  notify_on_failure: "backup_problems",
  notify_on_restore_success: "restore_success",
  notify_on_restore_failure: "restore_problems",
  notify_on_game_activity: "game_activity",
  notify_on_update: "updates",
};

export function errorText(e: unknown): string {
  return typeof e === "string" ? e : (e as Error).message;
}

/** One switch of `Prefs`, written the way whoever owns it wants it written.
 *  A failure is toasted here and thrown, so the switch goes back. */
export async function setPref(field: keyof api.Prefs, value: boolean): Promise<void> {
  const t = get(_);
  try {
    const notification = NOTIFICATION_SWITCHES[field];
    if (notification) {
      await changePrefs(() => api.setNotificationSwitch(notification, value));
    } else if (field === "ai_telemetry") {
      await changePrefs(() => api.setAiShare(value));
    } else if (field === "autostart") {
      const got = await changePrefs(() => api.setAutostart(value));
      if (got !== value) toastError(t("settings.autostart_rejected"));
    } else {
      await updatePrefs({ [field]: value });
      // Which bar a window wears is settled before it is shown, so the one on
      // screen keeps the one it opened with: say so, or the switch reads dead.
      if (field === "system_titlebar") toastSuccess(t("settings.system_titlebar_restart"));
    }
  } catch (e) {
    toastError(errorText(e));
    throw e;
  }
}
