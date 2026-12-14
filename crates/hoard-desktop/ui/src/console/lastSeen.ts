/**
 * What a page drew last, kept in memory for the next time it opens: the
 * Library and Stats draw it at once and refresh behind it, instead of a blank
 * page while they ask everything again. Tied to the session, so another
 * account never sees it; gone when the app closes.
 */
import { get } from "svelte/store";
import { auth } from "../lib/stores/auth";
import { cloud } from "../lib/stores/cloud";

const kept = new Map<string, { session: string; value: unknown }>();

/** Who is signed in, as a key: what keeps one account's leftovers away from
 *  another's. */
export function session(): string {
  return get(auth).user?.server_url ?? get(cloud).account?.user_id ?? "";
}

export function lastSeen<T>(page: string): T | null {
  const k = kept.get(page);
  return k && k.session === session() ? (k.value as T) : null;
}

export function keep<T>(page: string, value: T): void {
  kept.set(page, { session: session(), value });
}
