/**
 * Human-friendly byte formatting for the sidebar plan-usage indicator and
 * any other UI surface that surfaces storage numbers.
 *
 * Uses a 1024-base (binary) divisor but keeps the consumer-friendly
 * decimal labels (`kB`, `MB`, `GB`, `TB`) the rest of the dashboard already
 * uses. A perfect KiB/MiB pedant would object; in practice every consumer
 * storage UI on the market (Dropbox, iCloud, Drive) shows the same
 * compromise.
 *
 * Decimals (`decimals`, default 1) only where they say something: none on
 * bytes, none from 100 of a unit up, and never a trailing zero. "38 MB",
 * "1.1 GB", "342 MB".
 */
import { derived, fromStore } from "svelte/store";
import { _, locale } from "svelte-i18n";

/**
 * The BCP-47 tag `Intl` should format with: the language the user picked in the
 * app, never the machine's.
 *
 * Passing `undefined` to `toLocaleDateString` (which is what every call site used
 * to do) means "whatever the system says", so an English UI on a Spanish desktop
 * printed "domingo, 21 de septiembre" between English sentences. Plain `en` would
 * swing to the other extreme and print month-first American dates, so English maps
 * to `en-GB` and keeps the day-first order the rest of the app shows.
 */
export function intlLocale(tag: string | null | undefined): string {
  const code = (tag ?? "en").slice(0, 2).toLowerCase();
  return code === "en" ? "en-GB" : code;
}

/** The language on screen. Read through `fromStore`, so a line that prints a size
 *  repaints when the language changes, even with no translated word in it. */
const spoken = fromStore(locale);

/** The app language's decimal mark: "1,5 h" and "1,1 GB" in Spanish, German,
 *  French, Italian and Portuguese, "1.5" in English, Japanese and Chinese. */
export function decimalMark(): string {
  return (1.5).toLocaleString(intlLocale(spoken.current)).charAt(1);
}

const say = fromStore(_);

/** A message in the language on screen, for the plain functions that print one.
 *  Through `fromStore` as well, so what they print changes with the language. */
export function inWords(key: string, values: Record<string, string | number>): string {
  return say.current(key, { values });
}

/** The size units, smallest first. French counts in octets: "38 Mo", "1,1 Go". */
export function byteUnits(): string[] {
  const o = intlLocale(spoken.current) === "fr" ? "o" : "B";
  return ["", "k", "M", "G", "T", "P"].map((prefix) => prefix + o);
}

export function formatBytes(bytes: number, decimals = 1): string {
  const units = byteUnits();
  if (!bytes || bytes <= 0) return `0 ${units[0]}`;

  const k = 1024;
  // Floored at B as well: under one byte (an average, a rate) the logarithm is
  // negative and the index would land before the first unit.
  const i = Math.min(Math.max(0, Math.floor(Math.log(bytes) / Math.log(k))), units.length - 1);
  const value = bytes / Math.pow(k, i);
  const places = i === 0 || value >= 100 ? 0 : decimals;
  // 1048575 bytes is 1023.999 kB, which rounds to "1024 kB". When rounding
  // reaches the next unit, print that unit instead. PB has nowhere to go.
  if (i < units.length - 1 && Number(value.toFixed(places)) >= k) {
    return `1 ${units[i + 1]}`;
  }
  return `${String(Number(value.toFixed(places))).replace(".", decimalMark())} ${units[i]}`;
}

/**
 * "elden-ring" -> "Elden Ring". Purely cosmetic fallback for the visible
 * game name while the user hasn't set a per-device override (gameNames
 * store). The slug itself, the sync key, is never touched.
 */
export function prettifySlug(slug: string): string {
  return titleFromSlug(slug) || slug;
}

/** The consoles an emulator's saves are filed under, `SYSTEM_DIRS` in
 *  `hoard_agent::filegroup` (a test keeps the two equal). */
export const CONSOLES = new Set(
  (
    "nes fds snes sfc satellaview gb gbc gba gb2players nds n64 n64dd virtualboy pokemini sg1000 sg-1000 " +
    "mastersystem megadrive genesis gamegear sega32x segacd megacd saturn dreamcast psx psp pcengine pcenginecd " +
    "tg16 supergrafx pcfx ngp ngpc neogeo neogeocd wswan wonderswan wswanc wonderswancolor lynx jaguar atari2600 " +
    "atari5200 atari7800 atarist colecovision intellivision msx msx1 msx2 amiga500 amiga1200 amigacd32 c64 " +
    "zxspectrum amstradcpc x68000 x1 pc88 pc98 3do arcade mame fbneo vectrex channelf odyssey2"
  ).split(" "),
);

/** The consoles a slug can start with: those and the PS5, whose games the engine
 *  knows by their folder (`hoard_agent::anyps5`) and not by a console's name on it. */
const FILED_UNDER = new Set([...CONSOLES, "ps5"]);

/** The console and the game of a slug filed by console, `emu-snes-chrono-trigger`. */
export function splitConsole(slug: string): { console: string; title: string } | null {
  if (!slug.startsWith("emu-")) return null;
  const rest = slug.slice(4);
  for (const console of [rest.split("-", 1)[0], rest.split("-", 2).join("-")]) {
    if (FILED_UNDER.has(console) && rest.length > console.length + 1)
      return { console, title: rest.slice(console.length + 1) };
  }
  return null;
}

/** Whether an emulator goes by the game's serial, so that its name is in the lists of
 *  discs and not in the slug: `emu-ppsspp-ulus10160-1-03-states`. */
export function isNumbered(slug: string): boolean {
  return /^emu-(ppsspp|rpcs3|pcsx2|duckstation|dolphin)-/.test(slug);
}

/** The serial in one of those slugs, with what the emulator adds to it: `ULUS10466DATA`. */
export function serialOf(slug: string): string {
  return slug.replace(/^emu-(dolphin-wii|[^-]+)-|-states$/g, "").toUpperCase();
}

/** Whether it is a game's states in one of those, apart from its saves. */
export function isStates(slug: string): boolean {
  return isNumbered(slug) && slug.endsWith("-states");
}

/** "emu-snes-chrono-trigger" is Chrono Trigger: the front is where the engine
 *  files it, not its name. */
function withoutConsole(slug: string): string {
  return splitConsole(slug)?.title ?? (slug.startsWith("emu-") ? slug.slice(4) : slug);
}

/** The title in the path of a game that shares its folder
 *  (`saves/snes/Chrono Trigger (USA).*`), or `null` for any other path. */
export function titleFromSharedPath(path: string): string | null {
  if (!path.endsWith(".*")) return null;
  const stem = path.slice(Math.max(path.lastIndexOf("/"), path.lastIndexOf("\\")) + 1, -2);
  return stem.replace(/(\s*[([][^)\]]*[)\]])+$/, "").trim() || stem || null;
}

/**
 * Localised "x ago" for an ISO timestamp, relative to `now` (epoch ms).
 * Reuses the History route's relative strings so the two panels read the
 * same; `dashboard.time_yesterday` covers the 1-day case the mockup shows.
 * Future dates (clock skew) collapse to "just now". A timestamp `Date` cannot
 * read comes back as it is: as NaN it fell through every step and printed
 * "NaN days ago".
 *
 * A store, not a plain function, so the text repaints when the language changes:
 * reading `_` with `get()` froze whatever language was active at first render.
 */
export const fmtRelativeTime = derived(_, (t) => (iso: string, now: number = Date.now()): string => {
  const then = new Date(iso).getTime();
  if (Number.isNaN(then)) return iso;
  const diff = Math.max(0, Math.floor((now - then) / 1000));
  if (diff < 60) return t("history.relative_just_now");
  if (diff < 3600) {
    return t("history.relative_minutes", {
      values: { count: Math.floor(diff / 60) },
    });
  }
  if (diff < 86400) {
    return t("history.relative_hours", {
      values: { count: Math.floor(diff / 3600) },
    });
  }
  if (diff < 172800) return t("dashboard.time_yesterday");
  return t("history.relative_days", {
    values: { count: Math.floor(diff / 86400) },
  });
});

/** The same time, short and with no "ago": "18d", "5h", "20min". For the
 *  covers, where the check beside it already says it is the last backup and
 *  "Hace 18 d" on every tile read as filler (Dec 2026). Yesterday is "1d",
 *  so the column of pills keeps one shape. The units are the app's own words,
 *  not `Intl`'s narrow units: those write "3m" for minutes and months alike in
 *  English and differ between WebView2 and WebKitGTK. */
export const fmtShortAgo = derived(_, (t) => (iso: string, now: number = Date.now()): string => {
  const then = new Date(iso).getTime();
  if (Number.isNaN(then)) return iso;
  const diff = Math.max(0, Math.floor((now - then) / 1000));
  if (diff < 60) return t("history.short_now");
  if (diff < 3600) return t("history.short_minutes", { values: { count: Math.floor(diff / 60) } });
  if (diff < 86400) return t("history.short_hours", { values: { count: Math.floor(diff / 3600) } });
  return t("history.short_days", { values: { count: Math.floor(diff / 86400) } });
});

/** Calendar-day relative label for legacy `YYYY-MM-DD` entries that carry no
 *  time of day. Comparing local midnights avoids inventing fake hour counts
 *  (e.g. "20h" at 20:00 for a game played earlier today). */
export const fmtDayAgo = derived(
  _,
  (t) =>
    (day: string, short = false, now: number = Date.now()): string => {
      const m = /^(\d{4})-(\d{2})-(\d{2})$/.exec(day);
      if (!m) return day;
      const then = new Date(Number(m[1]), Number(m[2]) - 1, Number(m[3])).getTime();
      const cur = new Date(now);
      const today = new Date(cur.getFullYear(), cur.getMonth(), cur.getDate()).getTime();
      const days = Math.max(0, Math.round((today - then) / 86_400_000));
      if (days === 0) return t("history.group_today");
      if (days === 1) return short ? t("history.short_days", { values: { count: 1 } }) : t("dashboard.time_yesterday");
      return t(short ? "history.short_days" : "history.relative_days", { values: { count: days } });
    },
);

/** `toLocaleDateString` in the app's language. A store so the date repaints when
 *  the language changes, and so no call site has to remember `intlLocale`. */
export const fmtDate = derived(
  locale,
  (l) =>
    (iso: string | number | Date, opts?: Intl.DateTimeFormatOptions): string =>
      new Date(iso).toLocaleDateString(intlLocale(l), opts),
);

/** Bytes with their sign: "+2 MB" and "-2 MB" tell opposite stories about the
 *  same save. */
export function signedBytes(n: number): string {
  return `${n < 0 ? "-" : "+"}${formatBytes(Math.abs(n))}`;
}

/** A LOCAL day key (`YYYY-MM-DD`), the same shape playtime uses. */
export function dayKey(at: string | number | Date): string {
  const d = new Date(at);
  const pad = (n: number) => String(n).padStart(2, "0");
  return `${d.getFullYear()}-${pad(d.getMonth() + 1)}-${pad(d.getDate())}`;
}

/** A day as the title of what happened in it: today, yesterday, or its date,
 *  with the year only when it is another one. `short` fits it in a line. */
export const fmtDay = derived(
  [_, locale],
  ([t, l]) =>
    (iso: string, now: number = Date.now(), short = false): string => {
      const key = dayKey(iso);
      if (key === dayKey(now)) return t("history.group_today");
      const yesterday = new Date(now);
      yesterday.setDate(yesterday.getDate() - 1);
      if (key === dayKey(yesterday)) return t("history.group_yesterday");
      const at = new Date(iso);
      return at.toLocaleDateString(intlLocale(l), {
        weekday: short ? undefined : "long",
        day: "numeric",
        month: short ? "short" : "long",
        year: at.getFullYear() === new Date(now).getFullYear() ? undefined : "numeric",
      });
    },
);

/** The time of day alone, "21:22". */
export const fmtTime = derived(
  locale,
  (l) =>
    (iso: string | number | Date): string =>
      new Date(iso).toLocaleTimeString(intlLocale(l), { hour: "2-digit", minute: "2-digit" }),
);

/** Absolute companion for the relative time: "21/07/2026 17:47"-style. Seconds are
 *  noise at this granularity. */
export const fmtDateTime = derived(
  locale,
  (l) =>
    (iso: string | number | Date, opts?: Intl.DateTimeFormatOptions): string =>
      new Date(iso).toLocaleString(intlLocale(l), {
        year: "numeric",
        month: "2-digit",
        day: "2-digit",
        hour: "2-digit",
        minute: "2-digit",
        ...opts,
      }),
);

/** Thousands separators in the app's language: the catalogue's "21.926 games"
 *  read as a version number in an otherwise English window. */
export const fmtNumber = derived(
  locale,
  (l) =>
    (n: number, opts?: Intl.NumberFormatOptions): string =>
      n.toLocaleString(intlLocale(l), opts),
);

/** A readable name for a game we only know by its slug ("terraforming-mars" ->
 *  "Terraforming Mars"). For settings lists, where the catalogue's own title is
 *  not at hand and the raw slug reads like an error code. */
export function titleFromSlug(slug: string): string {
  return withoutConsole(slug)
    .split(/[-_]+/)
    .filter(Boolean)
    .map((w) => w.charAt(0).toUpperCase() + w.slice(1))
    .join(" ");
}
