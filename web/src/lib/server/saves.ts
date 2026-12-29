import data from '../saves/games.json';
import type { Locale } from '$lib/i18n/locales';
import type { Platform } from '$lib/platform';

/**
 * Generated "<game> save location" guides: one Markdown template per locale,
 * filled from `games.json`. That file is built offline from the community save
 * manifest (paths from PCGamingWiki) and Steam's popularity data, and only
 * keeps games with a real Windows save path, a Steam AppID and local saves
 * worth finding; online-first games are left out on purpose, because a page
 * per game only works while every page answers its query properly.
 *
 * The Steam Deck paths are precomputed the same way the agent expands a
 * Windows template inside a Proton prefix (`pathexpand.rs`).
 */

type Store = 'steam' | 'epic' | 'gog' | 'uplay' | 'origin' | 'rockstar' | 'xbox' | 'own';

export type Game = {
  n: string;
  s: string;
  a: number;
  /** Whose cloud keeps its saves; `own` is the game's own servers. `steam: false`
   *  is a checked no, and a missing `steam` is not knowing. */
  c: Partial<Record<Store, boolean>>;
  w: string[];
  d: string[];
  l: string[];
  m: string[];
  k: string[];
  /** What people type instead of the whole name: "RDR2", "GTA 5". */
  t?: string;
  /** Ubisoft numbers its editions: the one sold on Steam and its own. */
  u?: [string, string];
  /** ISO date its page was first published, when it wasn't with the first batch. */
  p?: string;
};

export const GAMES = data as Game[];
export const GAMES_PUBLISHED = '2026-11-05';
export const GAMES_UPDATED = '2026-12-28';
export const GAME_RELATED = [
  'where-does-steam-store-saves',
  'where-are-pc-game-saves-stored',
  'sync-saves-steam-deck-pc'
];

// Hand-written per-game guides live under `guides/content/<slug>/` rather than
// `games.json`, so `/saves` merges them in here for search and listing while
// keeping `bySlug` limited to the generated entries.
export const EDITORIAL_GAMES: readonly { n: string; s: string }[] = [
  { n: "Baldur's Gate 3", s: 'baldurs-gate-3' },
  { n: 'Crimson Desert', s: 'crimson-desert' },
  { n: 'Cyberpunk 2077', s: 'cyberpunk-2077' },
  { n: 'Elden Ring', s: 'elden-ring' },
  { n: 'GTA 6', s: 'gta-6' },
  { n: "Marvel's Spider-Man 2", s: 'spider-man-2' },
  { n: 'Palworld', s: 'palworld' }
];

const STORES: Store[] = ['steam', 'epic', 'gog', 'uplay', 'origin', 'rockstar', 'xbox', 'own'];

const SUFFIX = '-save-location';
const bySlug = new Map(GAMES.map((g) => [g.s + SUFFIX, g]));

export const gameSlug = (g: Pick<Game, 's'>) => g.s + SUFFIX;
export const gameSlugs = () => [...bySlug.keys()];
export const gameBySlug = (slug: string) => bySlug.get(slug) ?? null;

const code = (p: string) => '`' + p + '`';

type Folder = { dir: string; files: string[]; rank: number };

// `com.tobyfox.undertale` and `Profiles.backup` are folders all the same.
const isFile = (name: string) => /\.\w{1,7}$/.test(name) && !/^com\.|\.backup$/.test(name);

// The database names files as well as folders (`…\Hollow Knight\*.dat`), and a
// pattern opens nothing when it is pasted into the Explorer. 35 games had one
// as the answer in their first sentence. So: the folder, what to look for in
// it, and the best folder first, since Terraria leads with its achievements and
// Half-Life 2 with its key bindings.
function folders(paths: string[]): Folder[] {
  const found = new Map<string, Folder>();
  for (const path of paths) {
    const sep = path.includes('\\') ? '\\' : '/';
    const parts = path.split(sep);
    let cut = parts.findIndex((x) => x.includes('*'));
    if (cut < 0) cut = parts.length - (isFile(parts[parts.length - 1]) ? 1 : 0);
    const dir = parts.slice(0, cut).join(sep);
    const file = parts.slice(cut).join(sep);
    const rank = /backup/i.test(parts[cut - 1]) ? 3 : !file ? 0 : file.includes('*') ? 1 : 2;
    const f = found.get(dir) ?? { dir, files: [], rank };
    if (file) f.files.push(file);
    f.rank = Math.min(f.rank, rank);
    found.set(dir, f);
  }
  return [...found.values()].sort((a, b) => a.rank - b.rank);
}

const list = (paths: string[]) =>
  folders(paths)
    // A folder listed whole needs no file names next to it.
    .map(({ dir, files, rank }) =>
      rank && files.length ? `- ${code(dir)} (${files.map(code).join(', ')})` : `- ${code(dir)}`
    )
    .join('\n');
// Names go into Markdown prose; a stray `*` or `_` in a title would turn into
// emphasis, and `<`/`>` into raw HTML that the renderer then blanks.
const esc = (s: string) => s.replace(/([\\`*_[\]<>])/g, '\\$1');

type Ctx = {
  n: string;
  g: Game;
  /** The folder to send people to, on each system. */
  win: string;
  deck: string;
  linux: string | null;
  cloud: Store[];
  prefix: boolean;
  /** `deck` itself: Steam's own `userdata` is there before the first launch. */
  deckInPrefix: boolean;
};

type Template = {
  title: (n: string, t?: string) => string;
  desc: (n: string) => string;
  lead: (c: Ctx, stores: string) => string;
  where: (n: string) => string;
  win: string;
  deck: string;
  linux: string;
  mac: string;
  user: string;
  edition: (steam: string, own: string) => string;
  steamDir: string;
  source: (c: Ctx) => string;
  tip: (c: Ctx) => string;
  cfgTitle: string;
  cfg: (n: string, k: string) => string;
  manual: (c: Ctx) => string;
  hoard: (n: string) => string;
  faqTitle: string;
  qCloud: (n: string) => string;
  aCloud: (c: Ctx, stores: string) => string;
  qDeck: (n: string) => string;
  aDeck: (c: Ctx) => string;
  fixed: string;
  stores: Record<Store, string>;
  join: (xs: string[]) => string;
};

const joinWith = (and: string, sep = ', ') => (xs: string[]) =>
  xs.length < 2 ? xs.join('') : `${xs.slice(0, -1).join(sep)}${and}${xs.at(-1)}`;

// Chinese and Japanese put a space between their script and a Latin name.
const spaced = (s: string) =>
  `${/^\w/.test(s) ? ' ' : ''}${s}${/\w$/.test(s) ? ' ' : ''}`;

/** The sentence about the cloud: Steam's, somebody else's, none, or nothing
 *  at all when the database doesn't know. */
const cloudLine = (c: Ctx, yes: string, other: string, no: string) =>
  c.g.c.steam ? yes : c.g.c.steam === undefined ? '' : c.cloud.length ? other : no;

const named = (c: Ctx) => (c.g.t ? `${c.n} (${c.g.t})` : c.n);

// French elides "de" before a vowel: "d'Elden Ring", "de Hades".
const frDe = (n: string) => (/^[aeiouyàâéèêîôû]/i.test(n) ? `d'${n}` : `de ${n}`);

const T: Record<Locale, Template> = {
  en: {
    title: (n, t) =>
      t ? `${n} (${t}) save file location on PC & Steam Deck` : `${n} save file location (PC & Steam Deck)`,
    desc: (n) =>
      `Where ${n} keeps its saves on PC and Steam Deck, whether it has cloud saves, and how to back them up or move them to another PC.`,
    lead: (c, s) =>
      `${named(c)} keeps its saves in ${code(c.win)} on Windows.${cloudLine(c, ' It supports Steam Cloud, which keeps the latest save on your Steam account.', ` Steam Cloud doesn't cover it: its cloud saves go through ${s}.`, ' It has no Steam Cloud, so nothing copies that folder for you.')} [Hoard](/download) finds that folder on its own, backs it up every time the game saves and keeps it in sync between your PCs and a Steam Deck.`,
    where: (n) => `## Where ${n} keeps its saves`,
    win: '**Windows**',
    deck: '**Steam Deck and Linux (Proton)**',
    linux: '**Native Linux version**',
    mac: '**macOS**',
    user: "`<user-id>` is a folder named after your account's numeric ID; there is one for each account that has played the game on that machine.",
    edition: (steam, own) => `The last folder is the edition: ${code(steam)} is the one bought on Steam, ${code(own)} the one from Ubisoft Connect.`,
    steamDir: 'Paths under `C:\\Program Files (x86)\\Steam` assume Steam is in its default folder.',
    source: (c) =>
      `These locations come from PCGamingWiki, through the community save database Hoard uses for detection.${c.prefix ? ` The Steam Deck paths are the Windows paths inside the game's Proton prefix, \`compatdata/${c.g.a}\`, which appears after the game's first launch.` : ''}`,
    tip: (c) =>
      c.cloud.length
        ? `> **No version history in the cloud:** ${c.n}'s cloud saves keep only the latest one. [Try Hoard free](/download) to keep every version and sync automatically between PC and Steam Deck.`
        : `> **Protect this folder automatically:** without cloud saves, the only copy of ${c.n} lives on this disk. [Try Hoard free](/download) for automatic versioned backups and PC / Steam Deck sync.`,
    cfgTitle: '## Settings files',
    cfg: (n, k) => `${n} keeps settings such as graphics and controls apart from the saves, in ${code(k)}.`,
    manual: (c) => `## Back up ${c.n} saves or move them to another PC

1. Close the game.${c.g.c.steam ? " In Steam, turn Steam Cloud off for it (**Properties → General**), or it may put its own copy back." : ''}
2. Copy the folder above to another drive or a USB stick.
3. On the other PC, start the game once so it creates the folder, close it, and paste your copy there, replacing what it holds.

It works, as long as you remember to do it after every session. If you're changing computers, [this guide](/guides/transfer-game-saves-to-new-pc) covers the traps.`,
    hoard: (n) => `## Keep it backed up and in sync with Hoard

[Hoard](/download) is free and open source. It backs up your ${n} saves every time the game writes one and again when you quit, keeps a history you can go back to, and syncs the folder between your PCs and a Steam Deck. Only the files that changed travel, compressed, and every file is checked against its SHA-256 hash when it comes back.

1. Install Hoard and sign in to Hoard One, recommended for everyone, or point it at [your own server](/guides/self-host-hoard).
2. ${n} shows up on its own, detected from your Steam library and the community save database.
3. Play. When you quit, the first version appears in its **Versions** tab.`,
    faqTitle: '## Frequently asked questions',
    qCloud: (n) => `### Does ${n} have cloud saves?`,
    aCloud: (c, s) =>
      c.cloud.length
        ? `${c.g.c.steam === false ? 'Not through Steam Cloud, but it does have them' : 'Yes'}, according to the save database: ${s}. That cloud keeps only the latest save for your account, though, with no versions to go back to. Hoard keeps every version on top, on Hoard One or your own server.`
        : c.g.c.steam === false
          ? 'Not on Steam, according to the save database. Without a cloud, the only copy of the save is on that PC unless you make another; Hoard keeps one for you, with every version.'
          : `The save database doesn't say for ${c.n}, so check its store page. Either way, Hoard keeps its own copy with every version, on Hoard One or your own server.`,
    qDeck: (n) => `### Where are ${n} saves on Steam Deck?`,
    aDeck: (c) =>
      `In ${code(c.deck)}.${c.deckInPrefix ? " That folder sits inside the game's Proton prefix, so it only exists once the game has run at least once." : ''}${c.linux ? ` If you play the native Linux version instead, look in ${code(c.linux)}.` : ''}`,
    fixed: `### Is Hoard free?

Yes. The app, the command line and the server are free and open source (AGPL-3.0), and running your own server costs nothing but the machine. Hoard One, the managed server we recommend for everyone, is free too with 2 GB and three devices; Pro adds room for €1.99 a month.

### Does self-hosting send anything to Hoard?

No. On your own server there's no account with us and no telemetry to us: your saves, your users and your logs stay on your machine and never touch ours.`,
    stores: {
      steam: 'Steam Cloud', epic: 'the Epic Games Store', gog: 'GOG Galaxy',
      uplay: 'Ubisoft Connect', origin: 'the EA app', rockstar: 'the Rockstar Games Launcher',
      xbox: 'Xbox', own: "the game's own servers"
    },
    join: joinWith(' and ')
  },
  es: {
    title: (n) => `Dónde están las partidas de ${n} (PC y Steam Deck)`,
    desc: (n) =>
      `Dónde guarda ${n} sus partidas en PC y Steam Deck, si tiene partidas en la nube y cómo copiarlas o pasarlas a otro PC.`,
    lead: (c, s) =>
      `${named(c)} guarda sus partidas en ${code(c.win)} en Windows.${cloudLine(c, ' Es compatible con Steam Cloud, que mantiene la última partida en tu cuenta de Steam.', ` Steam Cloud no lo cubre: para la nube usa ${s}.`, ' No tiene Steam Cloud, así que nadie copia esa carpeta por ti.')} [Hoard](/download) encuentra esa carpeta solo, la copia cada vez que el juego guarda y la mantiene sincronizada entre tus PC y una Steam Deck.`,
    where: (n) => `## Dónde guarda ${n} las partidas`,
    win: '**Windows**',
    deck: '**Steam Deck y Linux (Proton)**',
    linux: '**Versión nativa de Linux**',
    mac: '**macOS**',
    user: '`<user-id>` es una carpeta con el número de tu cuenta; hay una por cada cuenta que ha jugado en esa máquina.',
    edition: (steam, own) => `La última carpeta es la edición: ${code(steam)} es la comprada en Steam y ${code(own)}, la de Ubisoft Connect.`,
    steamDir: 'Las rutas bajo `C:\\Program Files (x86)\\Steam` suponen que Steam está en su carpeta por defecto.',
    source: (c) =>
      `Estas ubicaciones salen de PCGamingWiki, a través de la base de datos comunitaria de partidas que Hoard usa para detectarlas.${c.prefix ? ` Las rutas de la Steam Deck son las de Windows dentro del prefijo de Proton del juego, \`compatdata/${c.g.a}\`, que aparece tras abrir el juego por primera vez.` : ''}`,
    tip: (c) =>
      c.cloud.length
        ? `> **Sin historial en la nube:** la nube de ${c.n} solo guarda el último estado. [Prueba Hoard gratis](/download) para conservar todas las versiones y sincronizar PC y Steam Deck.`
        : `> **Protege esta carpeta automáticamente:** sin nube, la única copia de ${c.n} está en este disco. [Prueba Hoard gratis](/download) para copias con historial y sync entre PC y Steam Deck.`,
    cfgTitle: '## Ficheros de ajustes',
    cfg: (n, k) => `${n} guarda los ajustes, como gráficos y controles, aparte de las partidas, en ${code(k)}.`,
    manual: (c) => `## Copiar las partidas de ${c.n} o pasarlas a otro PC

1. Cierra el juego.${c.g.c.steam ? ' En Steam, desactívale Steam Cloud (**Propiedades → General**), o puede volver a poner su copia.' : ''}
2. Copia la carpeta de arriba a otro disco o a un USB.
3. En el otro PC, abre el juego una vez para que cree la carpeta, ciérralo y pega ahí tu copia, sustituyendo lo que haya.

Funciona, siempre que te acuerdes de hacerlo después de cada sesión. Si vas a cambiar de ordenador, [esta guía](/guides/transfer-game-saves-to-new-pc) cuenta las trampas.`,
    hoard: (n) => `## Mantenlo copiado y sincronizado con Hoard

[Hoard](/download) es gratis y de código abierto. Copia las partidas de ${n} cada vez que el juego guarda y otra vez al salir, guarda un historial al que puedes volver y sincroniza la carpeta entre tus PC y una Steam Deck. Solo viajan los ficheros que han cambiado, comprimidos, y cada fichero se comprueba con su hash SHA-256 al volver.

1. Instala Hoard e inicia sesión en Hoard One, recomendado para todos, o apúntalo a [tu propio servidor](/guides/self-host-hoard).
2. ${n} aparece solo, detectado desde tu biblioteca de Steam y la base de datos comunitaria de partidas.
3. Juega. Al salir, la primera versión aparece en su pestaña **Versiones**.`,
    faqTitle: '## Preguntas frecuentes',
    qCloud: (n) => `### ¿${n} tiene partidas en la nube?`,
    aCloud: (c, s) =>
      c.cloud.length
        ? `${c.g.c.steam === false ? 'Con Steam Cloud no, pero sí las tiene' : 'Sí'}, según la base de datos de partidas: ${s}. Pero esa nube solo guarda la última partida de tu cuenta, sin versiones a las que volver. Hoard guarda además todas las versiones, en Hoard One o en tu propio servidor.`
        : c.g.c.steam === false
          ? 'No en Steam, según la base de datos de partidas. Sin nube, la única copia de la partida está en ese PC a menos que hagas otra; Hoard la hace por ti, con todas las versiones.'
          : `La base de datos de partidas no lo indica para ${c.n}, así que mira su página en la tienda. En cualquier caso, Hoard guarda su propia copia con todas las versiones, en Hoard One o en tu propio servidor.`,
    qDeck: (n) => `### ¿Dónde están las partidas de ${n} en la Steam Deck?`,
    aDeck: (c) =>
      `En ${code(c.deck)}.${c.deckInPrefix ? ' Esa carpeta está dentro del prefijo de Proton del juego, así que solo existe después de abrirlo al menos una vez.' : ''}${c.linux ? ` Si juegas a la versión nativa de Linux, mira en ${code(c.linux)}.` : ''}`,
    fixed: `### ¿Hoard es gratis?

Sí. La aplicación, la línea de comandos y el servidor son gratis y de código abierto (AGPL-3.0), y montar tu propio servidor no cuesta más que la máquina. Hoard One, el servidor gestionado que recomendamos a todos, también es gratis con 2 GB y tres dispositivos; Pro añade espacio por 1,99 € al mes.

### ¿El self-hosting envía algo a Hoard?

No. En tu propio servidor no hay cuenta con nosotros ni telemetría hacia nosotros: tus partidas, tus usuarios y tus logs se quedan en tu máquina y nunca tocan las nuestras.`,
    stores: {
      steam: 'Steam Cloud', epic: 'la Epic Games Store', gog: 'GOG Galaxy',
      uplay: 'Ubisoft Connect', origin: 'la app de EA', rockstar: 'el lanzador de Rockstar Games',
      xbox: 'Xbox', own: 'los servidores del propio juego'
    },
    join: joinWith(' y ')
  },
  de: {
    title: (n) => `${n}: Speicherort der Spielstände (PC & Steam Deck)`,
    desc: (n) =>
      `Wo ${n} auf PC und Steam Deck speichert, ob es Cloud-Spielstände hat und wie du sie sicherst oder auf einen anderen PC überträgst.`,
    lead: (c, s) =>
      `${named(c)} speichert unter Windows in ${code(c.win)}.${cloudLine(c, ' Es unterstützt Steam Cloud, das den neuesten Spielstand in deinem Steam-Konto hält.', ` Steam Cloud deckt es nicht ab, andere schon: ${s}.`, ' Es hat keine Steam Cloud, also kopiert niemand diesen Ordner für dich.')} [Hoard](/download) findet diesen Ordner von selbst, sichert ihn bei jedem Speichern und hält ihn zwischen deinen PCs und einem Steam Deck synchron.`,
    where: (n) => `## Wo ${n} die Spielstände ablegt`,
    win: '**Windows**',
    deck: '**Steam Deck und Linux (Proton)**',
    linux: '**Native Linux-Version**',
    mac: '**macOS**',
    user: '`<user-id>` ist ein Ordner mit der Nummer deines Kontos; es gibt einen pro Konto, das auf diesem Rechner gespielt hat.',
    edition: (steam, own) => `Der letzte Ordner steht für die Edition: ${code(steam)} ist die von Steam, ${code(own)} die von Ubisoft Connect.`,
    steamDir: 'Pfade unter `C:\\Program Files (x86)\\Steam` gehen davon aus, dass Steam im Standardordner liegt.',
    source: (c) =>
      `Diese Speicherorte stammen von PCGamingWiki, über die Community-Datenbank für Spielstände, mit der Hoard sie erkennt.${c.prefix ? ` Die Steam-Deck-Pfade sind die Windows-Pfade im Proton-Präfix des Spiels, \`compatdata/${c.g.a}\`, das nach dem ersten Start entsteht.` : ''}`,
    tip: (c) =>
      c.cloud.length
        ? `> **Kein Verlauf in der Cloud:** Die Cloud von ${c.n} hält nur den neuesten Stand. [Hoard kostenlos testen](/download) für jede Version und automatischen PC- und Steam-Deck-Sync.`
        : `> **Ordner automatisch schützen:** Ohne Cloud-Saves liegt die einzige Kopie von ${c.n} auf dieser Platte. [Hoard kostenlos testen](/download) für automatische Backups mit Verlauf und Sync.`,
    cfgTitle: '## Einstellungsdateien',
    cfg: (n, k) => `${n} legt Einstellungen wie Grafik und Steuerung getrennt von den Spielständen ab, in ${code(k)}.`,
    manual: (c) => `## Spielstände von ${c.n} sichern oder auf einen anderen PC übertragen

1. Beende das Spiel.${c.g.c.steam ? ' Schalte in Steam die Steam Cloud dafür aus (**Eigenschaften → Allgemein**), sonst spielt sie womöglich ihre eigene Kopie zurück.' : ''}
2. Kopiere den Ordner oben auf ein anderes Laufwerk oder einen USB-Stick.
3. Starte das Spiel auf dem anderen PC einmal, damit es den Ordner anlegt, beende es und füge deine Kopie dort ein; ersetze dabei, was drin ist.

Das klappt, solange du nach jeder Sitzung daran denkst. Wechselst du den Rechner, nennt [dieser Guide](/guides/transfer-game-saves-to-new-pc) die Fallen.`,
    hoard: (n) => `## Automatisch sichern und synchronisieren mit Hoard

[Hoard](/download) ist kostenlos und Open Source. Es sichert deine Spielstände von ${n} jedes Mal, wenn das Spiel speichert, und noch einmal beim Beenden, führt einen Verlauf, zu dem du zurückkehren kannst, und synchronisiert den Ordner zwischen deinen PCs und einem Steam Deck. Nur geänderte Dateien werden übertragen, komprimiert, und jede Datei wird bei der Rückkehr gegen ihren SHA-256-Hash geprüft.

1. Installiere Hoard und melde dich bei Hoard One an, empfohlen für alle, oder richte es auf [deinen eigenen Server](/guides/self-host-hoard).
2. ${n} erscheint von selbst, erkannt über deine Steam-Bibliothek und die Community-Datenbank für Spielstände.
3. Spiele. Beim Beenden erscheint die erste Version im Reiter **Versionen**.`,
    faqTitle: '## Häufige Fragen',
    qCloud: (n) => `### Hat ${n} Cloud-Spielstände?`,
    aCloud: (c, s) =>
      c.cloud.length
        ? `${c.g.c.steam === false ? 'Nicht über Steam Cloud, aber es hat welche' : 'Ja'}, laut der Spielstand-Datenbank: ${s}. Diese Cloud hält aber nur den neuesten Spielstand deines Kontos, ohne Versionen zum Zurückgehen. Hoard behält zusätzlich jede Version, auf Hoard One oder deinem eigenen Server.`
        : c.g.c.steam === false
          ? 'Nicht auf Steam, laut der Spielstand-Datenbank. Ohne Cloud liegt die einzige Kopie des Spielstands auf diesem PC, solange du keine weitere machst; Hoard macht sie für dich, mit jeder Version.'
          : `Die Spielstand-Datenbank sagt es für ${c.n} nicht, also sieh auf der Store-Seite nach. So oder so behält Hoard eine eigene Kopie mit jeder Version, auf Hoard One oder deinem eigenen Server.`,
    qDeck: (n) => `### Wo liegen die Spielstände von ${n} auf dem Steam Deck?`,
    aDeck: (c) =>
      `In ${code(c.deck)}.${c.deckInPrefix ? ' Dieser Ordner liegt im Proton-Präfix des Spiels und existiert daher erst, wenn das Spiel mindestens einmal gelaufen ist.' : ''}${c.linux ? ` Spielst du stattdessen die native Linux-Version, sieh in ${code(c.linux)} nach.` : ''}`,
    fixed: `### Ist Hoard kostenlos?

Ja. Die App, die Kommandozeile und der Server sind kostenlos und Open Source (AGPL-3.0), und ein eigener Server kostet dich nur die Hardware. Hoard One, der verwaltete Server, den wir allen empfehlen, ist ebenfalls kostenlos mit 2 GB und drei Geräten; Pro bringt mehr Platz für 1,99 € im Monat.

### Sendet Self-Hosting irgendetwas an Hoard?

Nein. Auf deinem eigenen Server gibt es kein Konto bei uns und keine Telemetrie an uns: Deine Spielstände, deine Nutzer und deine Logs bleiben auf deiner Maschine und berühren unsere nie.`,
    stores: {
      steam: 'Steam Cloud', epic: 'Epic Games Store', gog: 'GOG Galaxy',
      uplay: 'Ubisoft Connect', origin: 'EA App', rockstar: 'Rockstar Games Launcher',
      xbox: 'Xbox', own: 'die eigenen Server des Spiels'
    },
    join: joinWith(' und ')
  },
  fr: {
    title: (n) => `Emplacement des sauvegardes ${frDe(n)} (PC et Steam Deck)`,
    desc: (n) =>
      `Où ${n} range ses sauvegardes sur PC et Steam Deck, s'il a le cloud, et comment les sauvegarder ou les passer sur un autre PC.`,
    lead: (c, s) =>
      `${named(c)} range ses sauvegardes dans ${code(c.win)} sous Windows.${cloudLine(c, ' Il prend en charge Steam Cloud, qui garde la dernière sauvegarde sur votre compte Steam.', ` Steam Cloud ne le couvre pas : ses sauvegardes cloud passent par ${s}.`, " Il n'a pas Steam Cloud : personne ne copie ce dossier pour vous.")} [Hoard](/download) trouve ce dossier tout seul, le sauvegarde chaque fois que le jeu enregistre et le garde synchronisé entre vos PC et un Steam Deck.`,
    where: (n) => `## Où ${n} range ses sauvegardes`,
    win: '**Windows**',
    deck: '**Steam Deck et Linux (Proton)**',
    linux: '**Version Linux native**',
    mac: '**macOS**',
    user: "`<user-id>` est un dossier au numéro de votre compte ; il y en a un par compte ayant joué sur cette machine.",
    edition: (steam, own) => `Le dernier dossier correspond à l'édition : ${code(steam)} pour celle achetée sur Steam, ${code(own)} pour celle d'Ubisoft Connect.`,
    steamDir: 'Les chemins sous `C:\\Program Files (x86)\\Steam` supposent que Steam est dans son dossier par défaut.',
    source: (c) =>
      `Ces emplacements viennent de PCGamingWiki, via la base communautaire des sauvegardes que Hoard utilise pour la détection.${c.prefix ? ` Les chemins du Steam Deck sont les chemins Windows à l'intérieur du préfixe Proton du jeu, \`compatdata/${c.g.a}\`, qui apparaît après le premier lancement.` : ''}`,
    tip: (c) =>
      c.cloud.length
        ? `> **Pas d'historique dans le cloud :** le cloud ${frDe(c.n)} ne garde que la dernière sauvegarde. [Essayez Hoard gratuitement](/download) pour conserver chaque version entre PC et Steam Deck.`
        : `> **Protégez ce dossier automatiquement :** sans cloud, la seule copie ${frDe(c.n)} est sur ce disque. [Essayez Hoard gratuitement](/download) pour des sauvegardes versionnées entre PC et Steam Deck.`,
    cfgTitle: '## Fichiers de réglages',
    cfg: (n, k) => `${n} range les réglages, comme les graphismes et les commandes, à part des sauvegardes, dans ${code(k)}.`,
    manual: (c) => `## Copier les sauvegardes ${frDe(c.n)} ou les passer sur un autre PC

1. Fermez le jeu.${c.g.c.steam ? " Dans Steam, désactivez Steam Cloud pour ce jeu (**Propriétés → Général**), sinon il peut remettre sa propre copie." : ''}
2. Copiez le dossier ci-dessus sur un autre disque ou une clé USB.
3. Sur l'autre PC, lancez le jeu une fois pour qu'il crée le dossier, fermez-le, puis collez-y votre copie en remplaçant ce qu'il contient.

Ça marche, à condition d'y penser après chaque session. Si vous changez d'ordinateur, [ce guide](/guides/transfer-game-saves-to-new-pc) détaille les pièges.`,
    hoard: (n) => `## Sauvegarde et synchro automatiques avec Hoard

[Hoard](/download) est gratuit et open source. Il sauvegarde vos parties ${frDe(n)} chaque fois que le jeu en écrit une, puis encore quand vous quittez, garde un historique où revenir et synchronise le dossier entre vos PC et un Steam Deck. Seuls les fichiers modifiés voyagent, compressés, et chaque fichier est vérifié par son empreinte SHA-256 à son retour.

1. Installez Hoard et connectez-vous à Hoard One, recommandé pour tout le monde, ou pointez-le vers [votre propre serveur](/guides/self-host-hoard).
2. ${n} apparaît tout seul, détecté à partir de votre bibliothèque Steam et de la base de données communautaire des sauvegardes.
3. Jouez. En quittant, la première version apparaît dans son onglet **Versions**.`,
    faqTitle: '## Questions fréquentes',
    qCloud: (n) => `### ${n} a-t-il des sauvegardes cloud ?`,
    aCloud: (c, s) =>
      c.cloud.length
        ? `${c.g.c.steam === false ? 'Pas avec Steam Cloud, mais il en a' : 'Oui'}, d'après la base des sauvegardes : ${s}. Mais ce cloud ne garde que la dernière sauvegarde de votre compte, sans versions où revenir. Hoard garde en plus toutes les versions, sur Hoard One ou votre propre serveur.`
        : c.g.c.steam === false
          ? "Pas sur Steam, d'après la base des sauvegardes. Sans cloud, la seule copie de la sauvegarde est sur ce PC, à moins d'en faire une autre ; Hoard la fait pour vous, avec toutes les versions."
          : `La base des sauvegardes ne le précise pas pour ${c.n} : vérifiez sa page en boutique. Dans tous les cas, Hoard garde sa propre copie avec toutes les versions, sur Hoard One ou votre propre serveur.`,
    qDeck: (n) => `### Où sont les sauvegardes ${frDe(n)} sur Steam Deck ?`,
    aDeck: (c) =>
      `Dans ${code(c.deck)}.${c.deckInPrefix ? " Ce dossier se trouve dans le préfixe Proton du jeu : il n'existe donc qu'après au moins un lancement." : ''}${c.linux ? ` Si vous jouez à la version Linux native, regardez dans ${code(c.linux)}.` : ''}`,
    fixed: `### Hoard est-il gratuit ?

Oui. L'application, la ligne de commande et le serveur sont gratuits et open source (AGPL-3.0), et faire tourner votre propre serveur ne coûte que la machine. Hoard One, le serveur géré que nous recommandons à tous, est gratuit lui aussi avec 2 Go et trois appareils ; Pro ajoute de la place pour 1,99 € par mois.

### L'auto-hébergement envoie-t-il quelque chose à Hoard ?

Non. Sur votre propre serveur, il n'y a ni compte chez nous ni télémétrie vers nous : vos sauvegardes, vos utilisateurs et vos journaux restent sur votre machine et ne touchent jamais les nôtres.`,
    stores: {
      steam: 'Steam Cloud', epic: "l'Epic Games Store", gog: 'GOG Galaxy',
      uplay: 'Ubisoft Connect', origin: "l'application EA", rockstar: 'le Rockstar Games Launcher',
      xbox: 'Xbox', own: 'les serveurs du jeu'
    },
    join: joinWith(' et ')
  },
  it: {
    title: (n) => `Dove sono i salvataggi di ${n} (PC e Steam Deck)`,
    desc: (n) =>
      `Dove ${n} tiene i salvataggi su PC e Steam Deck, se ha i salvataggi nel cloud e come farne il backup o spostarli su un altro PC.`,
    lead: (c, s) =>
      `${named(c)} tiene i salvataggi in ${code(c.win)} su Windows.${cloudLine(c, " Supporta Steam Cloud, che conserva l'ultimo salvataggio nel tuo account Steam.", ` Steam Cloud non lo copre: per il cloud usa ${s}.`, ' Non ha Steam Cloud, quindi nessuno copia quella cartella per te.')} [Hoard](/download) trova quella cartella da solo, ne fa il backup ogni volta che il gioco salva e la tiene sincronizzata tra i tuoi PC e uno Steam Deck.`,
    where: (n) => `## Dove ${n} tiene i salvataggi`,
    win: '**Windows**',
    deck: '**Steam Deck e Linux (Proton)**',
    linux: '**Versione nativa per Linux**',
    mac: '**macOS**',
    user: "`<user-id>` è una cartella con il numero del tuo account; ce n'è una per ogni account che ha giocato su quella macchina.",
    edition: (steam, own) => `L'ultima cartella è l'edizione: ${code(steam)} è quella comprata su Steam, ${code(own)} quella di Ubisoft Connect.`,
    steamDir: 'I percorsi sotto `C:\\Program Files (x86)\\Steam` presumono che Steam sia nella sua cartella predefinita.',
    source: (c) =>
      `Queste posizioni vengono da PCGamingWiki, tramite il database comunitario dei salvataggi che Hoard usa per il rilevamento.${c.prefix ? ` I percorsi dello Steam Deck sono quelli di Windows dentro il prefisso Proton del gioco, \`compatdata/${c.g.a}\`, che compare dopo il primo avvio.` : ''}`,
    tip: (c) =>
      c.cloud.length
        ? `> **Nessuna cronologia nel cloud:** il cloud di ${c.n} tiene solo l'ultimo salvataggio. [Prova Hoard gratis](/download) per salvare ogni versione tra PC e Steam Deck.`
        : `> **Proteggi questa cartella in automatico:** senza cloud, l'unica copia di ${c.n} è su questo disco. [Prova Hoard gratis](/download) per backup con cronologia e sync tra PC e Steam Deck.`,
    cfgTitle: '## File di impostazioni',
    cfg: (n, k) => `${n} tiene le impostazioni, come grafica e comandi, separate dai salvataggi, in ${code(k)}.`,
    manual: (c) => `## Fare il backup dei salvataggi di ${c.n} o spostarli su un altro PC

1. Chiudi il gioco.${c.g.c.steam ? ' In Steam, disattiva Steam Cloud per il gioco (**Proprietà → Generale**), o potrebbe rimettere la sua copia.' : ''}
2. Copia la cartella qui sopra su un altro disco o su una chiavetta USB.
3. Sull'altro PC, avvia il gioco una volta perché crei la cartella, chiudilo e incolla lì la tua copia, sostituendo quello che contiene.

Funziona, finché ti ricordi di farlo dopo ogni sessione. Se stai cambiando computer, [questa guida](/guides/transfer-game-saves-to-new-pc) spiega le trappole.`,
    hoard: (n) => `## Backup e sync automatici con Hoard

[Hoard](/download) è gratuito e open source. Fa il backup dei salvataggi di ${n} ogni volta che il gioco ne scrive uno e di nuovo quando esci, tiene una cronologia a cui puoi tornare e sincronizza la cartella tra i tuoi PC e uno Steam Deck. Viaggiano solo i file cambiati, compressi, e ogni file viene verificato con il suo hash SHA-256 quando torna.

1. Installa Hoard e accedi a Hoard One, consigliato per tutti, oppure puntalo verso [il tuo server](/guides/self-host-hoard).
2. ${n} compare da solo, rilevato dalla tua libreria Steam e dal database comunitario dei salvataggi.
3. Gioca. Quando esci, la prima versione compare nella scheda **Versioni**.`,
    faqTitle: '## Domande frequenti',
    qCloud: (n) => `### ${n} ha i salvataggi nel cloud?`,
    aCloud: (c, s) =>
      c.cloud.length
        ? `${c.g.c.steam === false ? 'Non con Steam Cloud, ma li ha' : 'Sì'}, secondo il database dei salvataggi: ${s}. Quel cloud però conserva solo l'ultimo salvataggio del tuo account, senza versioni a cui tornare. Hoard in più conserva ogni versione, su Hoard One o sul tuo server.`
        : c.g.c.steam === false
          ? "Non su Steam, secondo il database dei salvataggi. Senza cloud, l'unica copia del salvataggio è su quel PC finché non ne fai un'altra; Hoard la fa per te, con ogni versione."
          : `Il database dei salvataggi non lo indica per ${c.n}, quindi controlla la sua pagina sul negozio. In ogni caso, Hoard tiene una sua copia con ogni versione, su Hoard One o sul tuo server.`,
    qDeck: (n) => `### Dove sono i salvataggi di ${n} su Steam Deck?`,
    aDeck: (c) =>
      `In ${code(c.deck)}.${c.deckInPrefix ? ' Quella cartella sta dentro il prefisso Proton del gioco, quindi esiste solo dopo che il gioco è stato avviato almeno una volta.' : ''}${c.linux ? ` Se giochi alla versione nativa per Linux, guarda in ${code(c.linux)}.` : ''}`,
    fixed: `### Hoard è gratuito?

Sì. L'app, la riga di comando e il server sono gratuiti e open source (AGPL-3.0), e far girare il tuo server non costa altro che la macchina. Hoard One, il server gestito che consigliamo a tutti, è gratuito anche lui con 2 GB e tre dispositivi; Pro aggiunge spazio per 1,99 € al mese.

### Il self-hosting invia qualcosa a Hoard?

No. Sul tuo server non c'è nessun account da noi e nessuna telemetria verso di noi: i tuoi salvataggi, i tuoi utenti e i tuoi log restano sulla tua macchina e non toccano mai i nostri.`,
    stores: {
      steam: 'Steam Cloud', epic: "l'Epic Games Store", gog: 'GOG Galaxy',
      uplay: 'Ubisoft Connect', origin: "l'app EA", rockstar: 'il Rockstar Games Launcher',
      xbox: 'Xbox', own: 'i server del gioco'
    },
    join: joinWith(' e ')
  },
  ja: {
    title: (n) => `${n} のセーブデータの場所（PC・Steam Deck）`,
    desc: (n) =>
      `${n} が PC と Steam Deck でセーブを置く場所、クラウドセーブの有無、バックアップや別の PC への移し方。`,
    lead: (c, s) =>
      `${named(c)} は Windows では ${code(c.win)} にセーブを保存します。${cloudLine(c, 'Steam クラウドに対応しており、最新のセーブが Steam アカウントに保管されます。', `Steam クラウドの対象外で、クラウドセーブは${spaced(s)}が担います。`, 'Steam クラウドに非対応なので、このフォルダーのコピーは自分で取るしかありません。')}[Hoard](/download) はこのフォルダーを自動で見つけ、ゲームがセーブするたびにバックアップし、PC と Steam Deck の間で同期を保ちます。`,
    where: (n) => `## ${n} のセーブの保存場所`,
    win: '**Windows**',
    deck: '**Steam Deck と Linux（Proton）**',
    linux: '**ネイティブ Linux 版**',
    mac: '**macOS**',
    user: '`<user-id>` はアカウントの数字 ID が名前になったフォルダーで、そのマシンで遊んだアカウントごとに 1 つあります。',
    edition: (steam, own) => `最後のフォルダーは購入したストアを表します。Steam 版が ${code(steam)}、Ubisoft Connect 版が ${code(own)} です。`,
    steamDir: '`C:\\Program Files (x86)\\Steam` から始まるパスは、Steam が既定のフォルダーにある場合です。',
    source: (c) =>
      `これらの場所は PCGamingWiki の情報で、Hoard が検出に使うコミュニティのセーブデータベースから取得しています。${c.prefix ? `Steam Deck のパスは、ゲームの Proton プレフィックス \`compatdata/${c.g.a}\` の中にある Windows のパスで、初回起動後に作られます。` : ''}`,
    tip: (c) =>
      c.cloud.length
        ? `> **クラウドには履歴がありません：** ${c.n} のクラウドは最新状態のみを保持します。[Hoard を無料で試す](/download)と全世代の履歴を残しつつ PC と Steam Deck を自動同期できます。`
        : `> **このフォルダーを自動保護：** クラウド非対応の場合、${c.n} のセーブはこのディスクにしかありません。[Hoard を無料で試す](/download)と履歴付き自動バックアップと PC・Steam Deck 同期が使えます。`,
    cfgTitle: '## 設定ファイル',
    cfg: (n, k) => `${n} はグラフィックや操作などの設定をセーブとは別に ${code(k)} に保存します。`,
    manual: (c) => `## ${c.n} のセーブをバックアップする・別の PC に移す

1. ゲームを終了します。${c.g.c.steam ? 'Steam でこのゲームの Steam クラウドをオフにします（**プロパティ → 一般**）。オンのままだと、クラウド側のセーブに戻されることがあります。' : ''}
2. 上のフォルダーを別のドライブか USB メモリにコピーします。
3. 移動先の PC でゲームを一度起動してフォルダーを作らせ、終了してから、コピーしたものを上書きで貼り付けます。

これで動きますが、遊ぶたびに忘れずに行う必要があります。PC を買い替えるときの落とし穴は[こちらのガイド](/guides/transfer-game-saves-to-new-pc)にまとめています。`,
    hoard: (n) => `## Hoard で自動バックアップと同期

[Hoard](/download) は無料のオープンソースです。ゲームがセーブを書くたびに、そして終了時にもう一度 ${n} のセーブをバックアップし、いつでも戻れる履歴を残し、フォルダーを PC と Steam Deck の間で同期します。転送されるのは変更されたファイルだけで、圧縮して送られ、戻ってきたファイルはすべて SHA-256 ハッシュで照合されます。

1. Hoard をインストールして、すべての人におすすめの Hoard One にサインインするか、[自分のサーバー](/guides/self-host-hoard) を指定します。
2. ${n} は Steam ライブラリとコミュニティのセーブデータベースから検出され、自動で表示されます。
3. プレイします。終了すると、最初のバージョンが**バージョン**タブに表示されます。`,
    faqTitle: '## よくある質問',
    qCloud: (n) => `### ${n} はクラウドセーブに対応していますか？`,
    aCloud: (c, s) =>
      c.cloud.length
        ? `${c.g.c.steam === false ? `Steam クラウドには非対応ですが、セーブデータベースによれば、クラウドセーブは${spaced(s)}で使えます。` : `はい。セーブデータベースによれば${spaced(s)}に対応しています。`}ただしこのクラウドが残すのはアカウントの最新のセーブだけで、戻れる世代はありません。Hoard はそれに加えてすべての世代を、Hoard One か自分のサーバーに残します。`
        : c.g.c.steam === false
          ? 'セーブデータベースによれば、Steam では対応していません。クラウドがなければ、別にコピーを取らない限りセーブはその PC にしかありません。Hoard がすべての世代とともにコピーを取ります。'
          : `セーブデータベースには ${c.n} についての記載がないので、ストアページで確認してください。いずれにしても、Hoard はすべての世代付きで独自のコピーを、Hoard One か自分のサーバーに残します。`,
    qDeck: (n) => `### Steam Deck での ${n} のセーブはどこですか？`,
    aDeck: (c) =>
      `${code(c.deck)} です。${c.deckInPrefix ? 'このフォルダーはゲームの Proton プレフィックスの中にあるため、ゲームを一度起動するまでは存在しません。' : ''}${c.linux ? `ネイティブ Linux 版で遊ぶ場合は ${code(c.linux)} を見てください。` : ''}`,
    fixed: `### Hoard は無料ですか？

はい。アプリ、コマンドライン、サーバーは無料のオープンソース（AGPL-3.0）で、自分のサーバーを動かすのにかかるのはマシン代だけです。すべての人におすすめの管理サーバーである Hoard One も 2 GB・3 台まで無料で、Pro は月 1.99 ユーロで容量を増やします。

### セルフホストすると Hoard に何か送られますか？

いいえ。自分のサーバーでは当方のアカウントも当方へのテレメトリーもありません。セーブ、ユーザー、ログはあなたのマシンに留まり、当方のマシンに触れることはありません。`,
    stores: {
      steam: 'Steam クラウド', epic: 'Epic Games Store', gog: 'GOG Galaxy',
      uplay: 'Ubisoft Connect', origin: 'EA app', rockstar: 'Rockstar Games Launcher',
      xbox: 'Xbox', own: 'ゲーム独自のサーバー'
    },
    join: joinWith('、', '、')
  },
  pt: {
    title: (n) => `Onde ficam os saves de ${n} (PC e Steam Deck)`,
    desc: (n) =>
      `Onde ${n} guarda os saves no PC e no Steam Deck, se tem saves na nuvem e como fazer backup ou passar para outro PC.`,
    lead: (c, s) =>
      `${named(c)} salva os jogos em ${code(c.win)} no Windows.${cloudLine(c, ' Ele tem suporte ao Steam Cloud, que guarda o save mais recente na sua conta Steam.', ` O Steam Cloud não cobre esse jogo: para a nuvem ele usa ${s}.`, ' Ele não tem Steam Cloud, então ninguém copia essa pasta por você.')} O [Hoard](/download) encontra essa pasta sozinho, faz backup sempre que o jogo salva e mantém tudo sincronizado entre seus PCs e o Steam Deck.`,
    where: (n) => `## Onde ${n} guarda os saves`,
    win: '**Windows**',
    deck: '**Steam Deck e Linux (Proton)**',
    linux: '**Versão nativa para Linux**',
    mac: '**macOS**',
    user: '`<user-id>` é uma pasta com o número da sua conta; existe uma para cada conta que jogou nessa máquina.',
    edition: (steam, own) => `A última pasta é a edição: ${code(steam)} é a comprada no Steam e ${code(own)}, a do Ubisoft Connect.`,
    steamDir: 'Os caminhos em `C:\\Program Files (x86)\\Steam` assumem que o Steam está na pasta padrão.',
    source: (c) =>
      `Esses caminhos vêm da PCGamingWiki, pelo banco de dados comunitário de saves que o Hoard usa para detecção.${c.prefix ? ` Os caminhos do Steam Deck são os caminhos do Windows dentro do prefixo Proton do jogo, \`compatdata/${c.g.a}\`, que só aparece depois da primeira vez que você abre o jogo.` : ''}`,
    tip: (c) =>
      c.cloud.length
        ? `> **Sem histórico na nuvem:** a nuvem de ${c.n} guarda só o save mais recente. [Teste o Hoard grátis](/download) para manter todas as versões e sincronizar PC e Steam Deck automaticamente.`
        : `> **Proteja essa pasta automaticamente:** sem nuvem, a única cópia de ${c.n} fica nesse disco. [Teste o Hoard grátis](/download) para backups automáticos com histórico e sync entre PC e Steam Deck.`,
    cfgTitle: '## Arquivos de configuração',
    cfg: (n, k) => `${n} guarda configurações como gráficos e controles à parte dos saves, em ${code(k)}.`,
    manual: (c) => `## Fazer backup dos saves de ${c.n} ou passar para outro PC

1. Feche o jogo.${c.g.c.steam ? ' No Steam, desative o Steam Cloud para ele (**Propriedades → Geral**), ou ele pode colocar a própria cópia de volta.' : ''}
2. Copie a pasta acima para outro disco ou um pen drive.
3. No outro PC, abra o jogo uma vez para ele criar a pasta, feche e cole sua cópia lá, substituindo o que houver.

Funciona, desde que você se lembre de fazer isso depois de cada sessão. Se você vai trocar de computador, [este guia](/guides/transfer-game-saves-to-new-pc) mostra as armadilhas.`,
    hoard: (n) => `## Backup e sincronização automáticos com o Hoard

O [Hoard](/download) é gratuito e open source. Ele faz backup dos seus saves de ${n} sempre que o jogo grava um e de novo quando você fecha, mantém um histórico para voltar atrás quando precisar e sincroniza a pasta entre seus PCs e o Steam Deck. Só os arquivos modificados são enviados, compactados, e cada arquivo é conferido pelo hash SHA-256 na volta.

1. Instale o Hoard e entre no Hoard One, recomendado para a maioria das pessoas, ou aponte para [seu próprio servidor](/guides/self-host-hoard).
2. ${n} aparece sozinho, detectado pela sua biblioteca Steam e pelo banco de dados comunitário de saves.
3. Jogue. Quando você sair, a primeira versão já aparece na aba **Versões**.`,
    faqTitle: '## Perguntas frequentes',
    qCloud: (n) => `### ${n} tem saves na nuvem?`,
    aCloud: (c, s) =>
      c.cloud.length
        ? `${c.g.c.steam === false ? 'Pelo Steam Cloud não, mas ele tem' : 'Sim'}, segundo o banco de dados de saves: ${s}. Mas essa nuvem guarda só o save mais recente da conta, sem versões anteriores para restaurar. O Hoard guarda todas as versões além disso, no Hoard One ou no seu próprio servidor.`
        : c.g.c.steam === false
          ? 'Não no Steam, segundo o banco de dados de saves. Sem nuvem, a única cópia do save fica nesse PC se você não fizer backup; o Hoard faz isso por você, com histórico de versões.'
          : `O banco de dados de saves não informa isso para ${c.n}, então vale conferir a página na loja. De qualquer forma, o Hoard mantém sua própria cópia com todas as versões, no Hoard One ou no seu próprio servidor.`,
    qDeck: (n) => `### Onde ficam os saves de ${n} no Steam Deck?`,
    aDeck: (c) =>
      `Em ${code(c.deck)}.${c.deckInPrefix ? ' Essa pasta fica dentro do prefixo Proton do jogo, então só existe depois que o jogo for aberto pelo menos uma vez.' : ''}${c.linux ? ` Se você joga a versão nativa para Linux, procure em ${code(c.linux)}.` : ''}`,
    fixed: `### O Hoard é gratuito?

Sim. O aplicativo, a linha de comando e o servidor são gratuitos e open source (AGPL-3.0), e rodar seu próprio servidor custa apenas a máquina. O Hoard One, servidor gerenciado recomendado para todo mundo, também é grátis com 2 GB e três dispositivos; o Pro adiciona espaço por € 1,99 por mês.

### O self-hosting envia alguma coisa para o Hoard?

Não. No seu próprio servidor não existe conta conosco nem telemetria para nós: seus saves, seus usuários e seus logs ficam na sua máquina e nunca passam pelas nossas.`,
    stores: {
      steam: 'Steam Cloud', epic: 'Epic Games Store', gog: 'GOG Galaxy',
      uplay: 'Ubisoft Connect', origin: 'o app da EA', rockstar: 'o Rockstar Games Launcher',
      xbox: 'Xbox', own: 'os servidores do próprio jogo'
    },
    join: joinWith(' e ')
  },
  zh: {
    title: (n) => `${n} 存档位置（PC 与 Steam Deck）`,
    desc: (n) => `${n} 在 PC 和 Steam Deck 上把存档放在哪里、是否支持云存档，以及如何备份或转移到另一台 PC。`,
    lead: (c, s) =>
      `在 Windows 上，${named(c)} 把存档放在 ${code(c.win)}。${cloudLine(c, '它支持 Steam 云，会把最新的存档保存在你的 Steam 账号里。', `Steam 云不覆盖它：它的云存档由${spaced(s)}提供。`, '它不支持 Steam 云，所以没有人会替你复制这个文件夹。')}[Hoard](/download) 会自己找到这个文件夹，在游戏每次存档时备份，并在你的 PC 和 Steam Deck 之间保持同步。`,
    where: (n) => `## ${n} 把存档放在哪里`,
    win: '**Windows**',
    deck: '**Steam Deck 与 Linux（Proton）**',
    linux: '**Linux 原生版本**',
    mac: '**macOS**',
    user: '`<user-id>` 是以你的账号数字 ID 命名的文件夹；在这台机器上玩过的每个账号各有一个。',
    edition: (steam, own) => `最后一层文件夹对应购买的版本：Steam 版是 ${code(steam)}，Ubisoft Connect 版是 ${code(own)}。`,
    steamDir: '以 `C:\\Program Files (x86)\\Steam` 开头的路径假定 Steam 装在默认文件夹。',
    source: (c) =>
      `这些位置来自 PCGamingWiki，经由 Hoard 用于检测的社区存档数据库获得。${c.prefix ? `Steam Deck 路径是游戏 Proton 前缀 \`compatdata/${c.g.a}\` 里的 Windows 路径，首次启动游戏后才会出现。` : ''}`,
    tip: (c) =>
      c.cloud.length
        ? `> **云存档不保留历史版本：** ${c.n} 的云端只存最新一份存档。[免费试用 Hoard](/download) 可保留每次存档快照，并在 PC 与 Steam Deck 之间自动同步。`
        : `> **自动保护此文件夹：** 没有云存档时，${c.n} 的唯一副本只在这块硬盘上。[免费试用 Hoard](/download) 可自动留存历史版本并同步到另一台 PC 或 Steam Deck。`,
    cfgTitle: '## 设置文件',
    cfg: (n, k) => `${n} 把画面、操作等设置与存档分开保存，位置是 ${code(k)}。`,
    manual: (c) => `## 备份 ${c.n} 的存档，或转移到另一台 PC

1. 关闭游戏。${c.g.c.steam ? '在 Steam 里为它关闭 Steam 云（**属性 → 通用**），否则它可能会把自己的那份存档放回来。' : ''}
2. 把上面的文件夹复制到另一块硬盘或 U 盘。
3. 在另一台 PC 上先启动一次游戏，让它建好文件夹，关闭游戏，再把你的副本粘贴进去，覆盖原有内容。

这样可行，只要你每次玩完都记得做一遍。如果你要换电脑，[这篇指南](/guides/transfer-game-saves-to-new-pc)讲了常见的陷阱。`,
    hoard: (n) => `## 用 Hoard 自动备份和同步

[Hoard](/download) 免费且开源。每次游戏写入存档时它都会备份你的 ${n} 存档，退出时再备份一次，保留可以随时回退的历史记录，并在你的 PC 和 Steam Deck 之间同步该文件夹。只有改动过的文件会被传输，而且经过压缩；每个文件取回时都会用 SHA-256 哈希校验。

1. 安装 Hoard 并登录 Hoard One（推荐所有人使用），或者把它指向[你自己的服务器](/guides/self-host-hoard)。
2. ${n} 会自动出现：Hoard 通过你的 Steam 库和社区存档数据库识别它。
3. 开始游戏。退出后，第一个版本就会出现在**版本**标签页里。`,
    faqTitle: '## 常见问题',
    qCloud: (n) => `### ${n} 支持云存档吗？`,
    aCloud: (c, s) =>
      c.cloud.length
        ? `${c.g.c.steam === false ? '不支持 Steam 云，但有别的云存档' : '支持'}，据存档数据库记载：${s}。不过它只保留该账号最新的存档，没有可以回退的版本。Hoard 会在此之上保留所有版本，存放在 Hoard One 或你自己的服务器上。`
        : c.g.c.steam === false
          ? '据存档数据库记载，在 Steam 上不支持。没有云的话，除非你另做一份，存档就只在那台 PC 上；Hoard 会替你做这份副本，并保留所有版本。'
          : `存档数据库没有记录 ${c.n} 的这项信息，请查看它的商店页面。无论如何，Hoard 都会保留一份带所有版本的副本，存放在 Hoard One 或你自己的服务器上。`,
    qDeck: (n) => `### ${n} 在 Steam Deck 上的存档在哪里？`,
    aDeck: (c) =>
      `在 ${code(c.deck)}。${c.deckInPrefix ? '这个文件夹位于游戏的 Proton 前缀里，所以要等游戏至少运行过一次才会出现。' : ''}${c.linux ? `如果你玩的是 Linux 原生版本，请看 ${code(c.linux)}。` : ''}`,
    fixed: `### Hoard 免费吗？

免费。应用、命令行和服务器都免费且开源（AGPL-3.0），运行你自己的服务器除了机器本身不花一分钱。我们推荐所有人使用的托管服务器 Hoard One 同样免费，提供 2 GB 和三台设备；Pro 每月 1.99 欧元，增加空间。

### 自托管会向 Hoard 发送任何东西吗？

不会。在你自己的服务器上，没有我们的账号，也没有发往我们的遥测：你的存档、你的用户和你的日志都留在你的机器上，从不接触我们的机器。`,
    stores: {
      steam: 'Steam 云', epic: 'Epic Games Store', gog: 'GOG Galaxy',
      uplay: 'Ubisoft Connect', origin: 'EA app', rockstar: 'Rockstar Games Launcher',
      xbox: 'Xbox', own: '游戏自己的服务器'
    },
    join: joinWith(' 和 ', '、')
  }
};

/** The part of a folder that can be pasted as is: `<user-id>` or `$SteamID`
 *  stands for a name only the reader's disk knows, and Explorer refuses a path
 *  that carries it. */
function pasteable(dir: string): string {
  const sep = dir.includes('\\') ? '\\' : '/';
  const parts = dir.split(sep);
  const cut = parts.findIndex((x) => /[<$]/.test(x));
  return cut < 0 ? dir : parts.slice(0, cut).join(sep);
}

/** The page for one game in one locale, as Markdown plus its metadata. */
export function gameMarkdown(g: Game, locale: Locale) {
  const t = T[locale] ?? T.en;
  const n = esc(g.n);
  const cloud = STORES.filter((s) => g.c[s]);
  const stores = t.join(cloud.map((s) => t.stores[s]));
  const prefix = g.d.some((p) => p.includes('/compatdata/'));
  const win = folders(g.w)[0].dir;
  const deck = folders(g.d)[0]?.dir ?? '';
  const linux = folders(g.l).find((f) => f.dir !== deck)?.dir ?? null;
  const deckInPrefix = deck.includes('/compatdata/');
  const c: Ctx = { n, g, win, deck, linux, cloud, prefix, deckInPrefix };
  const all = [...g.w, ...g.d, ...g.l, ...g.m];
  const body = [
    t.lead(c, stores),
    t.where(n),
    `${t.win}\n\n${list(g.w)}`,
    g.d.length ? `${t.deck}\n\n${list(g.d)}` : '',
    g.l.length ? `${t.linux}\n\n${list(g.l)}` : '',
    g.m.length ? `${t.mac}\n\n${list(g.m)}` : '',
    all.some((p) => p.includes('<user-id>')) ? t.user : '',
    g.u ? t.edition(...g.u) : '',
    all.some((p) => p.includes('Program Files (x86)\\Steam')) ? t.steamDir : '',
    t.source(c),
    // With the cloud unknown, neither version of the tip is ours to claim.
    cloud.length || g.c.steam === false ? t.tip(c) : '',
    g.k.length ? `${t.cfgTitle}\n\n${t.cfg(n, g.k[0])}` : '',
    t.manual(c),
    t.hoard(n),
    '<!-- faq -->',
    t.faqTitle,
    `${t.qCloud(n)}\n\n${t.aCloud(c, stores)}`,
    g.d.length ? `${t.qDeck(n)}\n\n${t.aDeck(c)}` : '',
    t.fixed
  ]
    .filter(Boolean)
    .join('\n\n');
  const paths: Partial<Record<Platform, string>> = { windows: pasteable(win) };
  // Steam runs a native build by default, on a Deck too; Proton is for the rest.
  if (linux || deck) paths.linux = pasteable(linux ?? deck);
  if (g.m.length) paths.macos = pasteable(folders(g.m)[0].dir);
  return { title: t.title(g.n, g.t), description: t.desc(g.n), body, paths };
}
