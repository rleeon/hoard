import { tick } from "svelte";

import type { Shelf } from "../api";
import { byKeys, navFocus } from "../actions/spatialNav";

/** The games of one emulator or console, shown as one tile that opens. */
export type ShelfGroup<T> = {
  shelf: Shelf;
  items: T[];
  /** Games, not items: one tracked in two folders is one. */
  games: number;
};

/** One tile of a grid. */
export type Row<T> =
  | { kind: "item"; item: T }
  | { kind: "shelf"; group: ShelfGroup<T> };

/**
 * Folds the games that share a shelf into one tile, where the first of them
 * stood, so that hundreds of cartridges don't bury the rest of the library. A
 * shelf with one game on it is that game.
 *
 * What `apart` says (a pinned game) also keeps a tile of its own: it was put at
 * the top to be found there, not inside something.
 */
export function shelve<T>(
  items: T[],
  of: (item: T) => { slug: string; shelf?: Shelf | null },
  apart: (slug: string) => boolean = () => false,
): Row<T>[] {
  const groups = new Map<string, ShelfGroup<T> & { slugs: Set<string> }>();
  for (const item of items) {
    const { slug, shelf } = of(item);
    if (!shelf) continue;
    const group = groups.get(shelf.id);
    if (group) {
      group.items.push(item);
      group.slugs.add(slug);
      group.games = group.slugs.size;
    } else {
      groups.set(shelf.id, { shelf, items: [item], games: 1, slugs: new Set([slug]) });
    }
  }

  const rows: Row<T>[] = [];
  const placed = new Set<string>();
  for (const item of items) {
    const { slug, shelf } = of(item);
    const group = shelf ? groups.get(shelf.id) : undefined;
    if (!group || group.games < 2 || apart(slug)) {
      rows.push({ kind: "item", item });
    } else if (!placed.has(group.shelf.id)) {
      placed.add(group.shelf.id);
      const { shelf, items, games } = group;
      rows.push({ kind: "shelf", group: { shelf, items, games } });
    }
  }
  return rows;
}

/** `data-nav-key` of a shelf's tile. */
export function shelfKey(id: string): string {
  return `shelf:${id}`;
}

/** Opening or closing a shelf swaps the whole grid, and the tile or button that
 *  was pressed goes with it. This brings `selector` into view, and takes the
 *  arrows there when it was them that pressed. */
export async function settleOn(selector: string): Promise<void> {
  const arrows = byKeys();
  await tick();
  const el = document.querySelector<HTMLElement>(selector);
  if (!el) return;
  el.scrollIntoView({ block: "nearest" });
  if (arrows) navFocus(el);
}
