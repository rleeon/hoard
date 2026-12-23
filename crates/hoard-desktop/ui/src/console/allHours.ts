/**
 * Every device's hours, as the server adds them up, asked once for the whole
 * console: the line under a game's name, its Stats tab and the Stats page all
 * read this one answer, so no two of them can disagree.
 */
import { derived, get, writable, type Readable } from "svelte/store";
import * as api from "../lib/api";
import type { PlaytimeSummary } from "../lib/api";
import { auth } from "../lib/stores/auth";
import { cloud } from "../lib/stores/cloud";
import { prefs } from "../lib/stores/prefs";
import { session } from "./lastSeen";

/** For a page that only wants the total right: the Library loads again on
 *  every backup, and each question also sends this device's hours. */
export const RECENT = 5 * 60_000;

const held = writable<{ session: string; hours: PlaytimeSummary } | null>(null);
let asked: { session: string; at: number; answer: Promise<PlaytimeSummary | null> } | null = null;
let waiting = false;

/** `null` until the server answers, for another account's answer, and while
 *  the hours are not shared (Settings, Privacy). */
export const allHours: Readable<PlaytimeSummary | null> = derived([held, prefs, auth, cloud], ([$held, $prefs]) =>
  $held && $prefs?.wrapple_telemetry !== false && $held.session === session() ? $held.hours : null,
);

/** Asks the server, unless it was asked less than `within` ms ago. Never
 *  throws: with no answer it gives `null` and the last one stays. */
export function askAllHours(within = 0): Promise<PlaytimeSummary | null> {
  if (get(prefs)?.wrapple_telemetry === false) return Promise.resolve(null);
  const who = session();
  if (asked && asked.session === who && (waiting || Date.now() - asked.at < within)) return asked.answer;
  waiting = true;
  const mine = { session: who, at: Date.now(), answer: Promise.resolve<PlaytimeSummary | null>(null) };
  mine.answer = api.syncPlaytime().then(
    (hours) => {
      if (asked === mine) waiting = false;
      if (session() === who) held.set({ session: who, hours });
      return hours;
    },
    () => {
      if (asked === mine) waiting = false;
      return null;
    },
  );
  asked = mine;
  return mine.answer;
}
