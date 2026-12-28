import { EDITORIAL_GAMES, GAMES, gameSlug } from '$lib/server/saves';

export { localeEntries as entries } from '$lib/i18n/entries';

// Every game, generated and hand-written. Only the name and the link travel:
// the paths behind each page stay on the server.
export const load = () => ({
  games: [...GAMES, ...EDITORIAL_GAMES]
    .sort((a, b) => a.n.localeCompare(b.n))
    .map((g) => ({ name: g.n, slug: gameSlug(g) }))
});
