/**
 * The games of a console, folded into one tile. A front end keeps every save of
 * a console in one folder, a file or two each, and the engine tracks them game
 * by game: forty SNES games were forty tiles among the rest (issue #145).
 */
import { splitConsole } from "../../lib/utils/format";
import { recency, type ConsoleGame, type Kind } from "./model";

type Name = { short: string; long: string };
const same = (name: string): Name => ({ short: name, long: name });

/** By the folder's name, the usual one of each console. What fits on a cover,
 *  and the name in full. */
const NAMES: Record<string, Name> = {
  nes: { short: "NES", long: "Nintendo NES" },
  fds: { short: "FDS", long: "Famicom Disk System" },
  snes: { short: "SNES", long: "Super Nintendo" },
  satellaview: same("Satellaview"),
  gb: same("Game Boy"),
  gbc: { short: "GB Color", long: "Game Boy Color" },
  gba: { short: "GBA", long: "Game Boy Advance" },
  nds: { short: "NDS", long: "Nintendo DS" },
  n64: { short: "N64", long: "Nintendo 64" },
  n64dd: { short: "N64DD", long: "Nintendo 64DD" },
  virtualboy: same("Virtual Boy"),
  pokemini: same("Pokémon Mini"),
  sg1000: same("SG-1000"),
  mastersystem: same("Master System"),
  megadrive: same("Mega Drive"),
  gamegear: same("Game Gear"),
  sega32x: { short: "32X", long: "Sega 32X" },
  segacd: same("Mega-CD"),
  saturn: { short: "Saturn", long: "Sega Saturn" },
  dreamcast: same("Dreamcast"),
  psx: same("PlayStation"),
  psp: same("PSP"),
  pcengine: same("PC Engine"),
  pcenginecd: same("PC Engine CD"),
  supergrafx: same("SuperGrafx"),
  pcfx: same("PC-FX"),
  ngp: { short: "NGP", long: "Neo Geo Pocket" },
  ngpc: { short: "NGPC", long: "Neo Geo Pocket Color" },
  neogeo: same("Neo Geo"),
  neogeocd: same("Neo Geo CD"),
  wswan: same("WonderSwan"),
  wswanc: { short: "WS Color", long: "WonderSwan Color" },
  lynx: { short: "Lynx", long: "Atari Lynx" },
  jaguar: { short: "Jaguar", long: "Atari Jaguar" },
  atari2600: same("Atari 2600"),
  atari5200: same("Atari 5200"),
  atari7800: same("Atari 7800"),
  atarist: same("Atari ST"),
  colecovision: same("ColecoVision"),
  intellivision: same("Intellivision"),
  msx: same("MSX"),
  msx2: same("MSX2"),
  amiga500: { short: "Amiga", long: "Commodore Amiga" },
  amigacd32: same("Amiga CD32"),
  c64: { short: "C64", long: "Commodore 64" },
  zxspectrum: same("ZX Spectrum"),
  amstradcpc: same("Amstrad CPC"),
  x68000: { short: "X68000", long: "Sharp X68000" },
  x1: { short: "X1", long: "Sharp X1" },
  pc88: same("PC-88"),
  pc98: same("PC-98"),
  "3do": same("3DO"),
  arcade: same("Arcade"),
  vectrex: same("Vectrex"),
  channelf: same("Channel F"),
  odyssey2: same("Odyssey²"),
};

/** The other names a console's folder goes by, one front end to the next. */
const ALSO: Record<string, string> = {
  sfc: "snes",
  gb2players: "gb",
  "sg-1000": "sg1000",
  genesis: "megadrive",
  megacd: "segacd",
  tg16: "pcengine",
  wonderswan: "wswan",
  wonderswancolor: "wswanc",
  msx1: "msx",
  amiga1200: "amiga500",
  mame: "arcade",
  fbneo: "arcade",
};

/** The console `slug`'s game is kept under. None for a PS5 game: it is a program
 *  of its own, in a folder of its own, like any other here. */
export function consoleOf(slug: string): string | null {
  const split = splitConsole(slug);
  if (!split) return null;
  const id = ALSO[split.console] ?? split.console;
  return id in NAMES ? id : null;
}

export const consoleName = (id: string): Name => NAMES[id] ?? same(id);

/** A console's tile, told from any game: no slug has an `@`. */
const TILE = "@";
export const tileSlug = (id: string): string => TILE + id;

/** Fewer games than this stay as they are: a tile holding one game is one press
 *  more to reach it. */
const MIN_GAMES = 2;

/** What a console counts as: something this machine backs up before a save only
 *  in the cloud, and that before what is only found or only played. */
const KINDS: Kind[] = ["tracked", "cloud", "detected", "played"];

function latest(values: (string | null)[]): string | null {
  const known = values.filter((v): v is string => !!v);
  return known.length ? known.reduce((a, b) => (Date.parse(b) > Date.parse(a) ? b : a)) : null;
}

/** `games` with each console's folded into one entry that adds them up, so it
 *  sorts, filters and tells its state like any game. `apart` are the ones that
 *  keep their own tile: a pinned game was pinned to be at hand. */
export function foldConsoles(games: ConsoleGame[], apart: (g: ConsoleGame) => boolean): ConsoleGame[] {
  const by = new Map<string, ConsoleGame[]>();
  for (const g of games) {
    const id = g.doubleOf || apart(g) ? null : consoleOf(g.slug);
    if (!id) continue;
    const list = by.get(id);
    if (list) list.push(g);
    else by.set(id, [g]);
  }
  const folded = new Set<ConsoleGame>();
  const tiles: ConsoleGame[] = [];
  for (const [id, inside] of by) {
    if (inside.length < MIN_GAMES) continue;
    for (const g of inside) folded.add(g);
    const kind = KINDS.find((k) => inside.some((g) => g.kind === k)) ?? "played";
    const ms = inside.map((g) => g.lastPlayedMs).filter((v) => v != null);
    tiles.push({
      slug: tileSlug(id),
      kind,
      catalogName: consoleName(id).long,
      saves: inside.filter((g) => g.kind === kind).flatMap((g) => g.saves),
      cloudOnly: [],
      detected: null,
      played: null,
      steamAppId: null,
      seconds: inside.reduce((n, g) => n + g.seconds, 0),
      secondsHere: inside.reduce((n, g) => n + g.secondsHere, 0),
      lastPlayed: latest(inside.map((g) => g.lastPlayed)),
      lastPlayedMs: ms.length ? Math.max(...ms) : null,
      lastBackup: latest(inside.map((g) => g.lastBackup)),
      console: { id, games: inside },
    });
  }
  return tiles.length ? [...games.filter((g) => !folded.has(g)), ...tiles] : games;
}

/** The game that stands for a console where only one can: the last one used. */
export function newestOf(g: ConsoleGame): ConsoleGame {
  return g.console ? g.console.games.reduce((a, b) => (recency(b) > recency(a) ? b : a)) : g;
}
