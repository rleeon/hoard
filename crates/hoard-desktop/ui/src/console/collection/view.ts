/**
 * What the Collection's list shows and in what order, shared between the grid
 * and the top bar, where the controls sit (`ListControls.svelte`). They act on
 * the whole list, and inside a game's page they read as that game's own.
 */
import { writable, type Writable } from "svelte/store";
import type { Filter, Order } from "./model";

const KEY = "hoard-console";

function remembered<T>(name: string, fallback: T): Writable<T> {
  let start = fallback;
  try {
    const v = localStorage.getItem(`${KEY}-${name}`);
    if (v !== null) start = JSON.parse(v) as T;
  } catch {
    /* best-effort */
  }
  const store = writable<T>(start);
  store.subscribe((value) => {
    try {
      localStorage.setItem(`${KEY}-${name}`, JSON.stringify(value));
    } catch {
      /* best-effort */
    }
  });
  return store;
}

export const listFilter = remembered<Filter>("filter", "all");
export const listOrder = remembered<Order>("order", "recent");

/** Games of each kind, for the filter's count. Set by the Collection. */
export const listCounts = writable<Record<Filter, number> | null>(null);

/** Live text filter for the Collection grid; cleared on route leave, not persisted. */
export const listQuery = writable<string>("");
