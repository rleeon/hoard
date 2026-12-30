/** Who keeps the games Steam Cloud syncs too, by default: asked in the first
 *  steps, changed in Settings › Sync. The service pauses and resumes those games
 *  as soon as it is saved. */
import type { SteamSaves } from "../../lib/api";
import { updatePrefs } from "../../lib/stores/prefs";
import { toastError } from "../../lib/stores/toasts";
import { errorText } from "./prefs";

export async function setSteamGames(keep: SteamSaves): Promise<void> {
  try {
    await updatePrefs({ steam_games: keep });
  } catch (e) {
    toastError(errorText(e));
  }
}
