/**
 * The game whose art is behind the whole console (`Stage.svelte`): the one
 * chosen in the Collection, and still the last one chosen while Settings,
 * Stats or a save's history is open.
 */
import { writable } from "svelte/store";

export type StageGame = { key: string; appId: number | null; slug: string };

export const stageGame = writable<StageGame | null>(null);
