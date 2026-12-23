/**
 * The age, the adult-art switch and the SteamGridDB key: written from the
 * first steps and from Settings › Covers and backgrounds alike. The age is a
 * statement and not a lock, so it changes either way; what it guards is that
 * adult art never shows without it.
 */
import { get } from "svelte/store";
import { _ } from "svelte-i18n";
import { checkSteamGridDbKey, forgetAdultArt, retryMissingArt } from "../../lib/stores/covers";
import { prefs, updatePrefs } from "../../lib/stores/prefs";
import { toastError, toastSuccess } from "../../lib/stores/toasts";
import { errorText } from "./prefs";

const shown = () => {
  const p = get(prefs);
  return p?.adult === true && !!p.adult_art;
};

/** Art changes only after the file says so: a failed save shows nothing new. */
async function change(patch: Parameters<typeof updatePrefs>[0], before: boolean): Promise<void> {
  try {
    await updatePrefs(patch);
  } catch (e) {
    toastError(errorText(e));
    throw e;
  }
  const after = shown();
  if (before && !after) await forgetAdultArt().catch(() => {});
  if (!before && after) await retryMissingArt().catch(() => {});
}

/** Under 18 also turns adult art off. */
export function setAdult(adult: boolean): Promise<void> {
  return change(adult ? { adult } : { adult, adult_art: false }, shown());
}

export function setAdultArt(on: boolean): Promise<void> {
  return change({ adult_art: on }, shown());
}

/** Where the person gets a key, after signing in there with Steam. */
export const STEAMGRIDDB_KEY_PAGE = "https://www.steamgriddb.com/profile/preferences/api";

/** Saves the key, or with an empty one takes it out. A key SteamGridDB refuses
 *  is not kept: saved, it would find nothing and never say why. With a new key
 *  every game without art is asked again. */
export async function setSteamGridDbKey(key: string): Promise<void> {
  const t = get(_);
  const trimmed = key.trim();
  if (trimmed) {
    const taken = await checkSteamGridDbKey(trimmed).catch(() => null);
    if (taken !== true) {
      toastError(t(taken === false ? "art.sgdb_bad" : "art.sgdb_unchecked"));
      return;
    }
  }
  try {
    await updatePrefs({ steamgriddb_key: trimmed || null });
  } catch (e) {
    toastError(errorText(e));
    return;
  }
  if (trimmed) {
    await retryMissingArt().catch(() => {});
    toastSuccess(t("art.sgdb_saved"));
  } else {
    toastSuccess(t("art.sgdb_removed"));
  }
}
