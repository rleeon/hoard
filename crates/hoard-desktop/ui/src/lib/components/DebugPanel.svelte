<script lang="ts">
  /**
   * Dev-only console for the states that are otherwise a pain to reach: a quota
   * about to burst, an account at its device limit, a plan that changed. It
   * paints over the account snapshot the UI reads (`stores/debug.ts`), it does
   * not talk to the server, so nothing here changes the account or the saves.
   *
   * Ctrl+Shift+D toggles it. `DEBUG_TOOLS` (`stores/debug.ts`) keeps it out of
   * the build the users get.
   */
  import { X, Bug } from "@lucide/svelte";
  import { locale } from "svelte-i18n";
  import { push, router } from "svelte-spa-router";

  import { cloud, manualSignIn } from "../stores/cloud";
  import {
    applyType,
    typeIsDefault,
    typeTune,
    type IconTune,
    applyStage,
    FADE_PRESETS,
    type FadeSide,
    LEGIBLE_PRESETS,
    sameStage,
    STAGE_DEFAULTS,
    STAGE_MIDDLE,
    STAGE_SOFT,
    type StageLegible,
    type StageMotion,
    stageTune,
    type StagePicture,
    type StageTune,
    type StageVeil,
    applySurfaces,
    SURFACE_DEFAULTS,
    surfaceTune,
    type SurfaceTune,
    clearOverrides,
    cloudOverrides,
    debugDeviceLimit,
    debugPanelOpen,
    debugPlanPreview,
    debugTourRequest,
    debugWelcomeRequest,
    debugTourStep,
    debugUpdateGate,
    type GatePreview,
    previewDeletedAccount,
    fakeLibrary,
    LOOK_DIM,
    LOOK_FADE,
    LOOK_SCALE,
    navTry,
    setFakeLibrary,
    setNavTry,
    type FocusLook,
    setOverrides,
    wizardPreview,
  } from "../stores/debug";
  import { routeForStep, type OnboardingStep } from "../stores/onboarding";
  import { planEvent, type PlanEvent } from "../stores/planEvents";
  import { errorDialog } from "../stores/error_dialog";
  import { TOUR_LENGTH } from "./TourOverlay.svelte";
  import {
    PERF_SWITCHES,
    perfCounts,
    perfOff,
    setAllPerfOff,
    setPerfOff,
  } from "../stores/perf";

  const GB = 1024 ** 3;

  // ---- words
  // The panel speaks Spanish when the app does: it is a tool for whoever
  // designs the app, and that is done in Spanish ("yo no sé qué probar
  // porque debug está en inglés", Dec 2026). Kept out of the eight locale files:
  // it never reaches a user, and the checker would want every line in all
  // eight (`scripts/check-i18n-keys.mjs`). A line missing here stays English.
  const ES: Record<string, string> = {
    debug: "depuración",
    close: "cerrar",
    less: "menos",
    more: "más",
    now: "ahora",
    none: "nada",
    off: "apagado",
    "as all": "como todos",
    // legibility
    legibility: "legibilidad",
    lighter: "más suave",
    stronger: "más fuerte",
    "button base": "base oscura de botones y pestañas",
    "text shadow": "sombra del texto",
    "icon shadow": "sombra del icono de estado",
    "Keeps the words and buttons over the picture readable. Open a game with light art (Plan B, Civilization VII) and move these while you look at its name, its facts, its buttons and its tabs. \"none\" takes everything away, to see what the art does with nothing helping. When one looks right, copy the numbers and send them.":
      "Lo que hace que se lean las letras y los botones encima del dibujo. Abre un juego con fondo claro (Plan B, Civilization VII) y mueve esto mirando su nombre, la línea de datos, los botones y las pestañas. «nada» lo quita todo, para ver qué hace el fondo sin ayuda. Cuando te guste cómo queda, copia los números y mándamelos.",
    // the focus on a cover, to try
    "the focus on a cover (to try)": "el foco en una carátula (para probar)",
    look: "estilo",
    yours: "tuya",
    mine: "mía",
    "how much it grows": "cuánto crece",
    "how dark the others go": "cuánto se apagan las demás",
    "the look's": "la del estilo",
    "(the look's)": "(la del estilo)",
    "Chosen: Apple TV's with mine's halo, no line, lifted on a shadow and a soft light that glides from cover to cover. The mouse does the same as the arrows. Before: what shipped until 13-12. Yours: the others dim, one white frame glides. Mine: the same frame, less growth and dimming. PS: bigger, thin white line. Xbox: thick white frame. Switch: blue frame that beats. Apple TV: deep shadow, light on its corner. Deck: soft glow and a gleam. The three knobs work with any look.":
      "Elegida: la de Apple TV con el halo de la mía, sin línea, levantada con una sombra y una luz suave que se desliza de carátula en carátula. El ratón hace lo mismo que las flechas. Antes: lo que había hasta el 13-12. Tuya: las demás se apagan y se desliza un marco blanco. Mía: el mismo marco, menos crecimiento y apagado. PS: más grande, línea blanca fina. Xbox: marco blanco grueso. Switch: marco azul que late. Apple TV: sombra honda y brillo en la esquina. Deck: halo suave y un destello. Los tres mandos sirven con cualquier estilo.",
    "how see-through the others go": "cuánta transparencia tienen las demás",
    chosen: "elegida",
    before: "antes",
    // test library
    "test library": "biblioteca de prueba",
    "games in the Collection": "juegos en la colección",
    "as it is": "la tuya",
    "Fills the Collection up to that many games with doubles of yours, to try a big library. A double is another way into its real game: same cover, and opening it opens the real one, so nothing made up reaches hoardd or the cloud. It stays on after closing the app, until you put it back.":
      "Llena la colección hasta ese número de juegos con dobles de los tuyos, para probar una biblioteca grande. Un doble es otra puerta a su juego de verdad: la misma carátula, y al abrirlo se abre el de verdad, así que nada inventado llega a hoardd ni a la nube. Sigue puesta aunque cierres la app, hasta que vuelvas a «la tuya».",
    // bottom fade
    "bottom fade": "desvanecido de abajo",
    "both at once": "los dos a la vez",
    "only the left": "solo el izquierdo",
    "only the right": "solo el derecho",
    short: "corto",
    long: "largo",
    "starts fading": "empieza a desvanecerse",
    "gone at": "desaparece del todo",
    "left at the bottom": "lo que queda abajo",
    "Left is the covers (and Settings' list), right is the page beside them. Pick what the sliders move: both at once, or one of them. The first two are distances above the window's bottom edge, the px at this window's size: whole above the first, gone below the second. \"left at the bottom\" lets some of it show under Sync and Automatic. When it looks right, copy the numbers and send them.":
      "El izquierdo son las carátulas (y la lista de Ajustes); el derecho, la página de al lado. Elige qué mueven los deslizadores: los dos a la vez o uno solo. Los dos primeros números son la distancia al borde de abajo de la ventana, y los px, a este tamaño de ventana: por encima del primero se ve entero y por debajo del segundo ya no se ve. «lo que queda abajo» deja ver algo debajo de Sync y Automático. Cuando te guste, copia los números y mándamelos.",
    // type
    type: "letra",
    "text weight": "grosor del texto",
    letters: "letras",
    "extra ink": "tinta extra",
    "Every letter is at 900 now, the heaviest Geist has, so weight only takes them down. Extra ink goes past it: an outline round every letter.":
      "Todas las letras están ya en 900, lo más grueso que tiene Geist, así que el grosor solo puede bajar. La tinta extra va más allá: un contorno alrededor de cada letra.",
    "icon stroke, all": "trazo de todos los iconos",
    "each its own": "cada uno el suyo",
    "icon size, all": "tamaño de todos los iconos",
    '"now" keeps the stylesheet\'s stroke: 3, the cloud 4, the green check 6. Size grows the room the icon takes too, and its stroke with it.':
      "«ahora» deja el trazo de los estilos: 3, la nube 4, el check verde 6. El tamaño agranda también el sitio que ocupa el icono, y su trazo con él.",
    "one icon": "un icono",
    stroke: "trazo",
    size: "tamaño",
    forget: "olvidar",
    "type back to the stylesheet": "letra como en los estilos",
    // stage
    stage: "fondo",
    middle: "medio",
    soft: "suave",
    'The picture behind the window. "now" is what ships: the art as it comes, sharp, dark only at the top under the bar. "soft" is how it was before, to compare. Picture changes are made live in Rust on the game on screen, a moment after you stop.':
      "El dibujo detrás de la ventana. «ahora» es lo que lleva la app: el arte tal como viene, nítido, oscuro solo arriba bajo la barra. «suave» es como era antes, para comparar. Los cambios del dibujo los hace Rust en vivo sobre el juego en pantalla, un momento después de soltar.",
    picture: "dibujo",
    "blur, left": "desenfoque, izquierda",
    "blur, right": "desenfoque, derecha",
    "soft until": "suave hasta",
    "sharp from": "nítido desde",
    "highlights from (1 = off)": "brillos desde (1 = apagado)",
    "highlights up to": "brillos hasta",
    "brightest overall (1 = off)": "brillo máximo (1 = apagado)",
    colour: "color",
    exposure: "exposición",
    "no wide art: cover blur": "sin arte ancho: desenfoque de la carátula",
    "no wide art: cover colour": "sin arte ancho: color de la carátula",
    veil: "velo",
    "left edge": "borde izquierdo",
    "left, 2nd": "izquierda, 2.º",
    "  at": "  en",
    "left, 3rd": "izquierda, 3.º",
    right: "derecha",
    "  from": "  desde",
    bottom: "abajo",
    "  reach": "  alcance",
    top: "arriba",
    "other pages": "otras páginas",
    "picture height": "altura del dibujo",
    "changing games": "al cambiar de juego",
    "fade out": "fundido de salida",
    "fade in": "fundido de entrada",
    "copy the numbers": "copiar los números",
    "back to now": "volver a ahora",
    // account
    "No cloud account in this session, so there is nothing to paint over.":
      "No hay cuenta de la nube en esta sesión, así que no hay nada que pintar encima.",
    "storage used": "espacio usado",
    of: "de",
    plan: "plan",
    free: "gratis",
    devices: "equipos",
    refused: "rechazado",
    "storage status": "estado del espacio",
    purging: "purgando",
    full: "lleno",
    grace: "gracia",
    "one-year pass (days from the end of its year)": "pase de un año (días desde que acaba su año)",
    "show reality again": "volver a lo real",
    "The account on screen is painted over. The service is unaffected.":
      "La cuenta en pantalla está pintada por encima. El servicio no se toca.",
    // onboarding
    onboarding: "bienvenida",
    "replay the tour from the start": "repetir el tour desde el principio",
    "the welcome window of 2.0": "la ventana de bienvenida de la 2.0",
    "welcome, step by step": "bienvenida, paso a paso",
    language: "idioma",
    choose: "elegir",
    terms: "términos",
    server: "servidor",
    done: "hecho",
    "back to the app": "volver a la app",
    // screens
    screens: "pantallas",
    "the tour, step": "el tour, paso",
    "welcome to Pro": "bienvenido a Pro",
    "leaving Pro": "te vas de Pro",
    "update screen": "pantalla de actualizar",
    required: "obligatoria",
    restart: "reiniciar",
    installing: "instalando",
    "account and this computer": "cuenta y este equipo",
    "account deleted": "cuenta borrada",
    "computer not linked": "equipo no vinculado",
    "an error": "un error",
    "sign in by hand": "entrar a mano",
    link: "enlace",
    failed: "falló",
    "Previews: their buttons only close them, nothing is changed for real. Esc closes them too.":
      "Vistas previas: sus botones solo las cierran, no cambian nada de verdad. Esc también las cierra.",
    "needs a signed-in account": "necesita una cuenta con sesión",
    "Preview: the wizard's buttons only move between steps. Picking a language is real.":
      "Vista previa: los botones del asistente solo pasan de un paso a otro. Elegir idioma sí es real.",
    // surfaces
    surfaces: "superficies",
    "floor (0 = pure black)": "suelo (0 = negro puro)",
    "left rail (0 = pure black)": "barra izquierda (0 = negro puro)",
    "left rail opacity": "opacidad de la barra izquierda",
    raised: "elevado",
    floating: "flotante",
    "tint hue": "tono del tinte",
    "tint strength": "fuerza del tinte",
    "surfaces back to the stylesheet": "superficies como en los estilos",
    // perf
    perf: "rendimiento",
    "off:": "apagar:",
    "page grain (blend overlay)": "grano de la página (mezcla)",
    "blurred cover backdrop": "fondo de carátula desenfocado",
    "cover images": "imágenes de carátulas",
    shadows: "sombras",
    "filters, backdrop blur": "filtros, desenfoque de fondo",
    "transitions, animations": "transiciones, animaciones",
    "pointer glow": "brillo del puntero",
    "icon hover moves": "movimiento de iconos al pasar",
    "dashboard 1 s clock": "reloj de 1 s del panel",
    "dashboard card refit": "reajuste de tarjetas del panel",
    "rounded corners": "esquinas redondeadas",
    "painting offscreen cards (content-visibility)": "pintar tarjetas fuera de pantalla (content-visibility)",
    "every card after the 60th": "cada tarjeta a partir de la 60",
    "bottom fade (mask on the scrolling pages)": "desvanecido de abajo (máscara en las páginas que se desplazan)",
    "all off": "apagar todo",
    "all on": "encender todo",
    "fps meter": "medidor de fps",
    worst: "peor",
    "refits/s": "reajustes/s",
  };
  const spanish = $derived(($locale ?? "").startsWith("es"));
  const tr = (s: string) => (spanish ? (ES[s] ?? s) : s);

  // ---- type
  // Steps small enough to see the difference, big enough not to take twenty
  // clicks. The stylesheets already put every letter at 900, where Geist
  // stops: the weight only goes down from there, `ink` goes past it.
  const WEIGHT_STEP = 25;
  const STROKE_STEP = 0.25;
  const SIZE_STEP = 0.1;
  const INK_STEP = 0.1;
  const STROKE_FROM = 2;
  const ASKED_ICONS = ["check", "cloud"];
  const round2 = (n: number) => Math.round(n * 100) / 100;
  const clamp = (n: number, lo: number, hi: number) => round2(Math.max(lo, Math.min(hi, n)));
  const percent = (z: number) => `${Math.round(z * 100)}%`;

  function tuneType(patch: Partial<typeof $typeTune>) {
    applyType({ ...$typeTune, ...patch });
  }

  // The icons on screen right now, read when the list opens, so a page
  // visited later brings its own.
  let iconNames = $state<string[]>(ASKED_ICONS);
  let picked = $state(ASKED_ICONS[0]);
  function findIcons() {
    const seen = new Set<string>();
    for (const svg of document.querySelectorAll("svg.lucide-icon")) {
      const name = Array.from(svg.classList).find((c) => c.startsWith("lucide-") && c !== "lucide-icon");
      if (name) seen.add(name.slice("lucide-".length));
    }
    const rest = [...seen].filter((n) => !ASKED_ICONS.includes(n)).sort();
    iconNames = [...ASKED_ICONS, ...rest];
  }
  const own = $derived<IconTune>($typeTune.icons[picked] ?? { stroke: null, size: null });
  function tuneIcon(name: string, patch: Partial<IconTune> | null) {
    const icons = { ...$typeTune.icons };
    const was: IconTune = icons[name] ?? { stroke: null, size: null };
    const next = patch === null ? null : { ...was, ...patch };
    if (next === null || (next.stroke === null && next.size === null)) delete icons[name];
    else icons[name] = next;
    tuneType({ icons });
  }

  // ---- stage
  const STAGE_PRESETS: [string, StageTune][] = [
    ["now", STAGE_DEFAULTS],
    ["middle", STAGE_MIDDLE],
    ["soft", STAGE_SOFT],
  ];
  const off = (n: number) => (n >= 1 ? tr("off") : String(n));
  const PICTURE_ROWS: {
    key: keyof StagePicture;
    label: string;
    min: number;
    max: number;
    step: number;
    show: (n: number) => string;
  }[] = [
    { key: "blurLeft", label: "blur, left", min: 0, max: 16, step: 0.5, show: String },
    { key: "blurRight", label: "blur, right", min: 0, max: 8, step: 0.2, show: String },
    { key: "splitFrom", label: "soft until", min: 0, max: 1, step: 0.05, show: percent },
    { key: "splitTo", label: "sharp from", min: 0, max: 1, step: 0.05, show: percent },
    { key: "knee", label: "highlights from (1 = off)", min: 0.05, max: 1, step: 0.01, show: off },
    { key: "ceiling", label: "highlights up to", min: 0.1, max: 1, step: 0.01, show: String },
    { key: "meanMax", label: "brightest overall (1 = off)", min: 0.05, max: 1, step: 0.01, show: off },
    { key: "saturation", label: "colour", min: 0.5, max: 1.6, step: 0.05, show: percent },
    { key: "exposure", label: "exposure", min: 0.4, max: 1.6, step: 0.05, show: percent },
    { key: "coverBlur", label: "no wide art: cover blur", min: 0, max: 120, step: 5, show: String },
    { key: "coverSaturation", label: "no wide art: cover colour", min: 0.5, max: 2, step: 0.05, show: percent },
  ];
  const VEIL_ROWS: { key: keyof StageVeil; label: string; min: number; max: number; step: number; unit: string }[] = [
    { key: "x0", label: "left edge", min: 0, max: 1, step: 0.02, unit: "" },
    { key: "x1", label: "left, 2nd", min: 0, max: 1, step: 0.02, unit: "" },
    { key: "x1At", label: "  at", min: 0, max: 100, step: 2, unit: "%" },
    { key: "x2", label: "left, 3rd", min: 0, max: 1, step: 0.02, unit: "" },
    { key: "x2At", label: "  at", min: 0, max: 100, step: 2, unit: "%" },
    { key: "x3", label: "right", min: 0, max: 1, step: 0.02, unit: "" },
    { key: "x3At", label: "  from", min: 0, max: 100, step: 2, unit: "%" },
    { key: "bottom", label: "bottom", min: 0, max: 1, step: 0.02, unit: "" },
    { key: "bottomReach", label: "  reach", min: 0, max: 100, step: 2, unit: "%" },
    { key: "top", label: "top", min: 0, max: 1, step: 0.02, unit: "" },
    { key: "topReach", label: "  reach", min: 0, max: 100, step: 2, unit: "%" },
    { key: "deep", label: "other pages", min: 0, max: 1, step: 0.02, unit: "" },
    { key: "y", label: "picture height", min: 0, max: 100, step: 5, unit: "%" },
  ];
  function tunePicture(key: keyof StagePicture, value: number) {
    applyStage({ ...$stageTune, picture: { ...$stageTune.picture, [key]: value } });
  }
  function tuneVeil(key: keyof StageVeil, value: number) {
    applyStage({ ...$stageTune, veil: { ...$stageTune.veil, [key]: value } });
  }
  const MOTION_ROWS: { key: keyof StageMotion; label: string; max: number }[] = [
    { key: "wait", label: "wait", max: 400 },
    { key: "fadeOut", label: "fade out", max: 600 },
    { key: "fadeIn", label: "fade in", max: 900 },
  ];
  function tuneMotion(key: keyof StageMotion, value: number) {
    applyStage({ ...$stageTune, motion: { ...$stageTune.motion, [key]: value } });
  }

  // ---- legibility: its own presets, and the stage's leave it as it is
  const LEGIBLE_ROWS: { key: keyof StageLegible; label: string; max: number }[] = [
    { key: "base", label: "button base", max: 1 },
    { key: "halo", label: "text shadow", max: 3 },
    { key: "icon", label: "icon shadow", max: 2 },
  ];
  function tuneLegible(key: keyof StageLegible, value: number) {
    applyStage({ ...$stageTune, legible: { ...$stageTune.legible, [key]: value } });
  }
  function pickStage(preset: StageTune) {
    applyStage({ ...preset, legible: $stageTune.legible, fade: $stageTune.fade });
  }

  // ---- bottom fade: both columns at once, or one of them
  type FadeTarget = "both" | "left" | "right";
  const FADE_TARGETS: [FadeTarget, string][] = [
    ["both", "both at once"],
    ["left", "only the left"],
    ["right", "only the right"],
  ];
  let fadeTarget = $state<FadeTarget>("both");
  const fadeShown = $derived(fadeTarget === "right" ? $stageTune.fade.right : $stageTune.fade.left);
  const FADE_ROWS: { key: keyof FadeSide; label: string; max: number; step: number }[] = [
    { key: "from", label: "starts fading", max: 400, step: 5 },
    { key: "to", label: "gone at", max: 400, step: 2 },
    { key: "rest", label: "left at the bottom", max: 1, step: 0.05 },
  ];
  function fadeIs(side: FadeSide): boolean {
    const same = (s: FadeSide) => JSON.stringify(s) === JSON.stringify(side);
    const { left, right } = $stageTune.fade;
    return fadeTarget === "both" ? same(left) && same(right) : same(fadeTarget === "left" ? left : right);
  }
  function setFade(side: FadeSide) {
    const fade = fadeTarget === "both" ? { left: side, right: side } : { ...$stageTune.fade, [fadeTarget]: side };
    applyStage({ ...$stageTune, fade });
  }
  function tuneFade(key: keyof FadeSide, value: number) {
    const side = { ...fadeShown, [key]: value };
    // `to` stays at or under `from`: a stop past the one before it cuts hard.
    if (key === "from") side.to = Math.min(side.to, side.from);
    if (key === "to") side.from = Math.max(side.from, side.to);
    setFade(side);
  }
  // The design unit at this window's size (`--u` in `console.css`), to give
  // the fade's distances in pixels too.
  function unitPx(): number {
    const box = document.querySelector<HTMLElement>(".cx")?.getBoundingClientRect();
    if (!box) return 1;
    const scale = Number(getComputedStyle(document.documentElement).getPropertyValue("--ui-scale")) || 1;
    return Math.min(box.height / 800, box.width / 1180) * scale;
  }

  // Frames in the last second, the slowest of them and how many card refits ran.
  // The meter's own requestAnimationFrame loop costs a little, so it is opt-in.
  let meter = $state(false);
  let fps = $state(0);
  let worstMs = $state(0);
  let refits = $state(0);
  $effect(() => {
    if (!meter || !$debugPanelOpen) return;
    let raf = 0;
    let frames = 0;
    let worst = 0;
    let last = performance.now();
    let since = last;
    let seenRefits = perfCounts.refit ?? 0;
    const step = (t: number) => {
      frames++;
      worst = Math.max(worst, t - last);
      last = t;
      if (t - since >= 1000) {
        fps = Math.round((frames * 1000) / (t - since));
        worstMs = Math.round(worst);
        const r = perfCounts.refit ?? 0;
        refits = r - seenRefits;
        seenRefits = r;
        frames = 0;
        worst = 0;
        since = t;
      }
      raf = requestAnimationFrame(step);
    };
    raf = requestAnimationFrame(step);
    return () => cancelAnimationFrame(raf);
  });

  // Cloud branch first, then the self-hosted one, in the order a user meets them.
  const WIZARD_STEPS: OnboardingStep[] = ["language", "age", "steam", "choose", "terms", "server", "token", "done"];

  function previewStep(step: OnboardingStep) {
    wizardPreview.set(true);
    push(routeForStep(step));
  }

  function replayTour() {
    tourStep(0);
  }

  // The previews below only make sense over the app's own screens: from the
  // wizard, back to the collection first.
  function toApp() {
    wizardPreview.set(false);
    if (router.location.startsWith("/onboarding")) push("/collection");
  }

  function tourStep(k: number) {
    toApp();
    debugTourStep.set(k);
    debugTourRequest.update((n) => n + 1);
  }

  function showWelcome() {
    toApp();
    debugWelcomeRequest.update((n) => n + 1);
  }

  function showPlan(ev: PlanEvent) {
    toApp();
    debugPlanPreview.set(true);
    planEvent.set(ev);
  }
  $effect(() => {
    if ($planEvent === null) debugPlanPreview.set(false);
  });

  const GATE_FACES: GatePreview[] = ["required", "restart", "installing"];

  function showSampleError() {
    errorDialog.set({
      title: "common.error_title",
      body: "common.error_generic",
      detail: "debug: a sample error, nothing failed",
    });
  }

  $effect(() => {
    if (!router.location.startsWith("/onboarding")) wizardPreview.set(false);
  });

  const tune = $derived($surfaceTune ?? SURFACE_DEFAULTS);
  function setTune(key: keyof SurfaceTune, value: number) {
    applySurfaces({ ...tune, [key]: value });
  }
  const SURFACE_SLIDERS: { key: keyof SurfaceTune; label: string; min: number; max: number; step: number }[] = [
    { key: "floor", label: "floor (0 = pure black)", min: 0, max: 0.2, step: 0.005 },
    { key: "sidebar", label: "left rail (0 = pure black)", min: 0, max: 0.3, step: 0.005 },
    { key: "sidebarAlpha", label: "left rail opacity", min: 0, max: 1, step: 0.01 },
    { key: "panel", label: "panel", min: 0.05, max: 0.35, step: 0.005 },
    { key: "raised", label: "raised", min: 0.05, max: 0.4, step: 0.005 },
    { key: "pop", label: "floating", min: 0.05, max: 0.45, step: 0.005 },
    { key: "hue", label: "tint hue", min: 0, max: 360, step: 1 },
    { key: "chroma", label: "tint strength", min: 0, max: 0.05, step: 0.001 },
  ];

  const account = $derived($cloud.account);
  // The real limit, ignoring an override, so the percentage slider means the
  // same thing after you have already moved it.
  const limitGb = $derived(
    account && account.storage_limit_bytes > 0
      ? account.storage_limit_bytes / GB
      : 5,
  );

  let pct = $state(0);
  $effect(() => {
    if (!account || account.storage_limit_bytes <= 0) return;
    if ($cloudOverrides?.storage_used_bytes === undefined) {
      pct = Math.round(
        (account.storage_used_bytes / account.storage_limit_bytes) * 100,
      );
    }
  });

  /** A plan is not one field. The server resolves the whole set from it
   *  (`plans.rs`), so switching to Pro here has to move the device and storage
   *  ceilings with it or the panel shows a Pro account still capped at 3
   *  devices, which is a state that cannot happen. */
  function applyPlan(next: "free" | "pro") {
    const GB_ = 1024 ** 3;
    setOverrides(
      next === "pro"
        ? {
            plan: "pro",
            devices_limit: -1,
            storage_limit_bytes: 100 * GB_,
            max_save_size_bytes: 10 * GB_,
          }
        : {
            plan: "free",
            devices_limit: 3,
            storage_limit_bytes: 2 * GB_,
            max_save_size_bytes: 1 * GB_,
          },
    );
  }

  /** A Pro account on a pass whose year ends `daysFromEnd` days from now
   *  (negative: still running). The month of Pro after it comes with it, as
   *  the server would send it. */
  function applyPass(daysFromEnd: number) {
    const DAY = 24 * 60 * 60 * 1000;
    const end = Date.now() - daysFromEnd * DAY;
    applyPlan("pro");
    setOverrides({
      subscription_status: "active",
      subscription_interval: "once",
      renews_at: new Date(end).toISOString(),
      pro_until: new Date(end + 30 * DAY).toISOString(),
      cancel_at: null,
    });
  }

  function applyQuota(next: number) {
    pct = next;
    const limit = limitGb * GB;
    setOverrides({
      storage_used_bytes: Math.round((limit * next) / 100),
      storage_limit_bytes: limit,
      storage_status: next >= 100 ? "full" : next >= 80 ? "purging" : "ok",
    });
  }
</script>

{#snippet stepper(r: {
  label: string;
  shown: string;
  value: number;
  min: number;
  max: number;
  step: number;
  set: (v: number) => void;
})}
  <div class="mb-1 flex items-baseline justify-between gap-2">
    <span class="shrink-0">{r.label}</span>
    <span class="truncate text-zinc-100">{r.shown}</span>
  </div>
  <div class="mb-1 flex gap-1">
    <button
      type="button"
      class="w-8 rounded border border-zinc-700 py-0.5 hover:border-violet-500 hover:text-zinc-100"
      onclick={() => r.set(r.value - r.step)}
      aria-label="{r.label}, {tr('less')}">-</button
    >
    <input
      type="range"
      min={r.min}
      max={r.max}
      step={r.step}
      value={r.value}
      oninput={(e) => r.set(Number((e.currentTarget as HTMLInputElement).value))}
      class="min-w-0 flex-1 accent-violet-500"
      aria-label={r.label}
    />
    <button
      type="button"
      class="w-8 rounded border border-zinc-700 py-0.5 hover:border-violet-500 hover:text-zinc-100"
      onclick={() => r.set(r.value + r.step)}
      aria-label="{r.label}, {tr('more')}">+</button
    >
  </div>
{/snippet}

{#snippet presets(items: { label: string; on: boolean; pick: () => void }[])}
  <div class="mb-3 flex gap-1">
    {#each items as item (item.label)}
      <button
        type="button"
        class="flex-1 rounded border px-0.5 py-0.5 {item.on
          ? 'border-violet-500 text-zinc-100'
          : 'border-zinc-700 hover:border-violet-500'}"
        onclick={item.pick}>{item.label}</button
      >
    {/each}
  </div>
{/snippet}

{#if $debugPanelOpen}
  <div
    class="fixed bottom-4 right-4 z-[450] max-h-[80vh] w-80 overflow-y-auto rounded-lg border border-violet-500/40 bg-layer-3 p-3 font-mono text-xs text-zinc-300 shadow-2xl"
  >
    <header class="mb-3 flex items-center justify-between">
      <span class="flex items-center gap-1.5 font-semibold text-violet-300">
        <Bug size={13} /> {tr("debug")}
      </span>
      <button
        type="button"
        class="text-zinc-500 hover:text-zinc-200"
        onclick={() => debugPanelOpen.set(false)}
        aria-label={tr("close")}
      >
        <X size={14} />
      </button>
    </header>

    <div class="mb-4 border-b border-white/[0.08] pb-3">
      <span class="mb-2 block font-semibold text-violet-300">{tr("legibility")}</span>
      {@render presets(
        LEGIBLE_PRESETS.map(([label, preset]) => ({
          label: tr(label),
          on: JSON.stringify($stageTune.legible) === JSON.stringify(preset),
          pick: () => applyStage({ ...$stageTune, legible: preset }),
        })),
      )}
      {#each LEGIBLE_ROWS as row (row.key)}
        {@render stepper({
          label: tr(row.label),
          shown: percent($stageTune.legible[row.key]),
          value: $stageTune.legible[row.key],
          min: 0,
          max: row.max,
          step: 0.05,
          set: (v) => tuneLegible(row.key, clamp(v, 0, row.max)),
        })}
      {/each}
      <p class="mb-2 text-[10px] leading-tight text-zinc-500">
        {tr(
          'Keeps the words and buttons over the picture readable. Open a game with light art (Plan B, Civilization VII) and move these while you look at its name, its facts, its buttons and its tabs. "none" takes everything away, to see what the art does with nothing helping. When one looks right, copy the numbers and send them.',
        )}
      </p>
      <div class="flex gap-1">
        <button
          type="button"
          class="flex-1 rounded border border-zinc-700 py-0.5 hover:border-violet-500 hover:text-zinc-100"
          onclick={() => navigator.clipboard?.writeText(JSON.stringify($stageTune.legible))}
        >
          {tr("copy the numbers")}
        </button>
        <button
          type="button"
          class="flex-1 rounded border border-zinc-700 py-0.5 hover:border-violet-500 hover:text-zinc-100"
          onclick={() => applyStage({ ...$stageTune, legible: STAGE_DEFAULTS.legible })}
        >
          {tr("back to now")}
        </button>
      </div>
    </div>

    <div class="mb-4 border-b border-white/[0.08] pb-3">
      <span class="mb-2 block font-semibold text-violet-300">{tr("bottom fade")}</span>
      {@render presets(
        FADE_TARGETS.map(([target, label]) => ({
          label: tr(label),
          on: fadeTarget === target,
          pick: () => (fadeTarget = target),
        })),
      )}
      {@render presets(
        FADE_PRESETS.map(([label, preset]) => ({
          label: tr(label),
          on: fadeIs(preset),
          pick: () => setFade(preset),
        })),
      )}
      {#each FADE_ROWS as row (row.key)}
        {@render stepper({
          label: tr(row.label),
          shown:
            row.key === "rest"
              ? percent(fadeShown.rest)
              : `${fadeShown[row.key]} · ${Math.round(fadeShown[row.key] * unitPx())} px`,
          value: fadeShown[row.key],
          min: 0,
          max: row.max,
          step: row.step,
          set: (v) => tuneFade(row.key, clamp(v, 0, row.max)),
        })}
      {/each}
      <p class="mb-2 text-[10px] leading-tight text-zinc-500">
        {tr(
          'Left is the covers (and Settings\' list), right is the page beside them. Pick what the sliders move: both at once, or one of them. The first two are distances above the window\'s bottom edge, the px at this window\'s size: whole above the first, gone below the second. "left at the bottom" lets some of it show under Sync and Automatic. When it looks right, copy the numbers and send them.',
        )}
      </p>
      <div class="flex gap-1">
        <button
          type="button"
          class="flex-1 rounded border border-zinc-700 py-0.5 hover:border-violet-500 hover:text-zinc-100"
          onclick={() => navigator.clipboard?.writeText(JSON.stringify($stageTune.fade))}
        >
          {tr("copy the numbers")}
        </button>
        <button
          type="button"
          class="flex-1 rounded border border-zinc-700 py-0.5 hover:border-violet-500 hover:text-zinc-100"
          onclick={() => applyStage({ ...$stageTune, fade: STAGE_DEFAULTS.fade })}
        >
          {tr("back to now")}
        </button>
      </div>
    </div>

    <div class="mb-4 border-b border-white/[0.08] pb-3">
      <span class="mb-2 block font-semibold text-violet-300">{tr("the focus on a cover (to try)")}</span>
      <span class="mb-1 block text-zinc-400">{tr("look")}</span>
      {#each [["blend", "before", "yours"], ["mine", "ps", "xbox"], ["switch", "tv", "deck"]] as row (row[0])}
        {@render presets(
          (row as FocusLook[]).map((look) => ({
            label: {
              blend: tr("chosen"),
              before: tr("before"),
              yours: tr("yours"),
              mine: tr("mine"),
              ps: "PS",
              xbox: "Xbox",
              switch: "Switch",
              tv: "Apple TV",
              deck: "Deck",
            }[look],
            on: $navTry.look === look,
            pick: () => setNavTry({ ...$navTry, look }),
          })),
        )}
      {/each}
      {@render stepper({
        label: tr("how much it grows"),
        shown: `${Math.round(($navTry.scale ?? LOOK_SCALE[$navTry.look]) * 100)} %${$navTry.scale == null ? " " + tr("(the look's)") : ""}`,
        value: $navTry.scale ?? LOOK_SCALE[$navTry.look],
        min: 1,
        max: 1.35,
        step: 0.01,
        set: (v) => setNavTry({ ...$navTry, scale: Math.round(clamp(v, 1, 1.35) * 100) / 100 }),
      })}
      {@render presets(
        [null, 1.1, 1.15, 1.2, 1.25].map((v) => ({
          label: v == null ? tr("the look's") : `${Math.round(v * 100)}`,
          on: $navTry.scale === v,
          pick: () => setNavTry({ ...$navTry, scale: v }),
        })),
      )}
      {@render stepper({
        label: tr("how dark the others go"),
        shown: `${Math.round(($navTry.dim ?? LOOK_DIM[$navTry.look]) * 100)} %${$navTry.dim == null ? " " + tr("(the look's)") : ""}`,
        value: $navTry.dim ?? LOOK_DIM[$navTry.look],
        min: 0,
        max: 0.8,
        step: 0.05,
        set: (v) => setNavTry({ ...$navTry, dim: Math.round(clamp(v, 0, 0.8) * 100) / 100 }),
      })}
      {@render presets(
        [null, 0, 0.3, 0.55, 0.75].map((v) => ({
          label: v == null ? tr("the look's") : `${Math.round(v * 100)}`,
          on: $navTry.dim === v,
          pick: () => setNavTry({ ...$navTry, dim: v }),
        })),
      )}
      {@render stepper({
        label: tr("how see-through the others go"),
        shown: `${Math.round(($navTry.fade ?? LOOK_FADE[$navTry.look]) * 100)} %${$navTry.fade == null ? " " + tr("(the look's)") : ""}`,
        value: $navTry.fade ?? LOOK_FADE[$navTry.look],
        min: 0,
        max: 0.7,
        step: 0.05,
        set: (v) => setNavTry({ ...$navTry, fade: Math.round(clamp(v, 0, 0.7) * 100) / 100 }),
      })}
      {@render presets(
        [null, 0, 0.2, 0.35, 0.5].map((v) => ({
          label: v == null ? tr("the look's") : `${Math.round(v * 100)}`,
          on: $navTry.fade === v,
          pick: () => setNavTry({ ...$navTry, fade: v }),
        })),
      )}
      <p class="text-[10px] leading-tight text-zinc-500">
        {tr(
          "Chosen: Apple TV's with mine's halo, no line, lifted on a shadow and a soft light that glides from cover to cover. The mouse does the same as the arrows. Before: what shipped until 13-12. Yours: the others dim, one white frame glides. Mine: the same frame, less growth and dimming. PS: bigger, thin white line. Xbox: thick white frame. Switch: blue frame that beats. Apple TV: deep shadow, light on its corner. Deck: soft glow and a gleam. The three knobs work with any look.",
        )}
      </p>
    </div>

    <div class="mb-4 border-b border-white/[0.08] pb-3">
      <span class="mb-2 block font-semibold text-violet-300">{tr("type")}</span>
      {@render stepper({
        label: tr("text weight"),
        shown: `${$typeTune.weight} · ${tr("letters")} ${Math.max(100, Math.min(900, 900 + $typeTune.weight))}`,
        value: $typeTune.weight,
        min: -500,
        max: 0,
        step: WEIGHT_STEP,
        set: (v) => tuneType({ weight: clamp(v, -500, 0) }),
      })}
      {@render presets(
        [0, -100, -200, -300, -500].map((w) => ({
          label: w === 0 ? tr("now") : String(w),
          on: $typeTune.weight === w,
          pick: () => tuneType({ weight: w }),
        })),
      )}
      {@render stepper({
        label: tr("extra ink"),
        shown: $typeTune.ink === 0 ? tr("none") : `${$typeTune.ink}px`,
        value: $typeTune.ink,
        min: 0,
        max: 1.5,
        step: INK_STEP,
        set: (v) => tuneType({ ink: clamp(v, 0, 1.5) }),
      })}
      <p class="mb-3 text-[10px] leading-tight text-zinc-500">
        {tr(
          "Every letter is at 900 now, the heaviest Geist has, so weight only takes them down. Extra ink goes past it: an outline round every letter.",
        )}
      </p>

      {@render stepper({
        label: tr("icon stroke, all"),
        shown: $typeTune.stroke === null ? tr("each its own") : String($typeTune.stroke),
        value: $typeTune.stroke ?? STROKE_FROM,
        min: 0.5,
        max: 6,
        step: STROKE_STEP,
        set: (v) => tuneType({ stroke: clamp(v, 0.5, 6) }),
      })}
      {@render presets(
        [null, 2, 2.5, 3, 4].map((k) => ({
          label: k === null ? tr("now") : String(k),
          on: $typeTune.stroke === k,
          pick: () => tuneType({ stroke: k }),
        })),
      )}
      {@render stepper({
        label: tr("icon size, all"),
        shown: percent($typeTune.size),
        value: $typeTune.size,
        min: 0.5,
        max: 2.5,
        step: SIZE_STEP,
        set: (v) => tuneType({ size: clamp(v, 0.5, 2.5) }),
      })}
      <p class="mb-3 text-[10px] leading-tight text-zinc-500">
        {tr(
          '"now" keeps the stylesheet\'s stroke: 3, the cloud 4, the green check 6. Size grows the room the icon takes too, and its stroke with it.',
        )}
      </p>

      <label class="mb-1 flex items-center justify-between gap-2" for="dbg-icon">
        <span>{tr("one icon")}</span>
        <select
          id="dbg-icon"
          class="min-w-0 flex-1 rounded border border-zinc-700 bg-layer-3 px-1 py-0.5 text-zinc-100"
          bind:value={picked}
          onfocus={findIcons}
          onpointerdown={findIcons}
        >
          {#each iconNames as name (name)}
            <option value={name}>{name}{$typeTune.icons[name] ? " *" : ""}</option>
          {/each}
        </select>
      </label>
      {@render stepper({
        label: `${tr("stroke")}: ${picked}`,
        shown: own.stroke === null ? tr("as all") : String(own.stroke),
        value: own.stroke ?? $typeTune.stroke ?? STROKE_FROM,
        min: 0.5,
        max: 6,
        step: STROKE_STEP,
        set: (v) => tuneIcon(picked, { stroke: clamp(v, 0.5, 6) }),
      })}
      {@render presets(
        [null, 3, 4, 5, 6].map((k) => ({
          label: k === null ? tr("as all") : String(k),
          on: own.stroke === k,
          pick: () => tuneIcon(picked, { stroke: k }),
        })),
      )}
      {@render stepper({
        label: `${tr("size")}: ${picked}`,
        shown: own.size === null ? tr("as all") : percent(own.size),
        value: own.size ?? $typeTune.size,
        min: 0.5,
        max: 2.5,
        step: SIZE_STEP,
        set: (v) => tuneIcon(picked, { size: clamp(v, 0.5, 2.5) }),
      })}
      {@render presets(
        [null, 1.2, 1.4, 1.6, 2].map((z) => ({
          label: z === null ? tr("as all") : percent(z),
          on: own.size === z,
          pick: () => tuneIcon(picked, { size: z }),
        })),
      )}
      {#if Object.keys($typeTune.icons).length > 0}
        <ul class="mb-3 space-y-0.5">
          {#each Object.entries($typeTune.icons) as [name, t] (name)}
            <li class="flex items-center justify-between">
              <button type="button" class="text-left hover:text-zinc-100" onclick={() => (picked = name)}>
                {name}: {t.stroke ?? tr("as all")} · {t.size === null ? tr("as all") : percent(t.size)}
              </button>
              <button
                type="button"
                class="px-1 text-zinc-500 hover:text-zinc-100"
                onclick={() => tuneIcon(name, null)}
                aria-label="{tr('forget')} {name}">x</button
              >
            </li>
          {/each}
        </ul>
      {/if}
      <button
        type="button"
        class="w-full rounded border border-zinc-700 px-2 py-1 hover:border-emerald-500 hover:text-emerald-300 disabled:opacity-40"
        onclick={() => applyType(null)}
        disabled={typeIsDefault($typeTune)}
      >
        {tr("type back to the stylesheet")}
      </button>
    </div>

    <div class="mb-4 border-b border-white/[0.08] pb-3">
      <span class="mb-2 block font-semibold text-violet-300">{tr("stage")}</span>
      {@render presets(
        STAGE_PRESETS.map(([label, preset]) => ({
          label: tr(label),
          on: sameStage({ ...$stageTune, legible: preset.legible, fade: preset.fade }, preset),
          pick: () => pickStage(preset),
        })),
      )}
      <p class="mb-2 text-[10px] leading-tight text-zinc-500">
        {tr(
          'The picture behind the window. "now" is what ships: the art as it comes, sharp, dark only at the top under the bar. "soft" is how it was before, to compare. Picture changes are made live in Rust on the game on screen, a moment after you stop.',
        )}
      </p>

      <span class="mb-1 block text-zinc-400">{tr("picture")}</span>
      {#each PICTURE_ROWS as row (row.key)}
        {@render stepper({
          label: tr(row.label),
          shown: row.show($stageTune.picture[row.key]),
          value: $stageTune.picture[row.key],
          min: row.min,
          max: row.max,
          step: row.step,
          set: (v) => tunePicture(row.key, clamp(v, row.min, row.max)),
        })}
      {/each}

      <span class="mb-1 mt-2 block text-zinc-400">{tr("veil")}</span>
      {#each VEIL_ROWS as row (row.key)}
        {@render stepper({
          label: tr(row.label),
          shown: row.unit ? `${$stageTune.veil[row.key]}${row.unit}` : String($stageTune.veil[row.key]),
          value: $stageTune.veil[row.key],
          min: row.min,
          max: row.max,
          step: row.step,
          set: (v) => tuneVeil(row.key, clamp(v, row.min, row.max)),
        })}
      {/each}

      <span class="mb-1 mt-2 block text-zinc-400">{tr("changing games")}</span>
      {#each MOTION_ROWS as row (row.key)}
        {@render stepper({
          label: tr(row.label),
          shown: `${$stageTune.motion[row.key]} ms`,
          value: $stageTune.motion[row.key],
          min: 0,
          max: row.max,
          step: 10,
          set: (v) => tuneMotion(row.key, clamp(v, 0, row.max)),
        })}
      {/each}
      <div class="mt-2 flex gap-1">
        <button
          type="button"
          class="flex-1 rounded border border-zinc-700 py-0.5 hover:border-violet-500 hover:text-zinc-100"
          onclick={() => navigator.clipboard?.writeText(JSON.stringify($stageTune))}
        >
          {tr("copy the numbers")}
        </button>
        <button
          type="button"
          class="flex-1 rounded border border-zinc-700 py-0.5 hover:border-violet-500 hover:text-zinc-100"
          onclick={() => applyStage(null)}
        >
          {tr("back to now")}
        </button>
      </div>
    </div>

    {#if !account}
      <p class="text-zinc-500">
        {tr("No cloud account in this session, so there is nothing to paint over.")}
      </p>
    {:else}
      <label class="mb-1 flex items-baseline justify-between" for="dbg-quota">
        <span>{tr("storage used")}</span>
        <span class="text-zinc-100">{pct}% {tr("of")} {limitGb.toFixed(0)} GB</span>
      </label>
      <input
        id="dbg-quota"
        type="range"
        min="0"
        max="110"
        bind:value={pct}
        oninput={() => applyQuota(pct)}
        class="mb-1 w-full accent-violet-500"
      />
      <div class="mb-3 flex gap-1">
        {#each [0, 50, 80, 95, 100] as p (p)}
          <button
            type="button"
            class="rounded border border-zinc-700 px-1.5 py-0.5 hover:border-violet-500 hover:text-zinc-100"
            onclick={() => applyQuota(p)}
          >
            {p}%
          </button>
        {/each}
      </div>

      <div class="mb-3">
        <span class="mb-1 block">{tr("plan")}</span>
        <div class="flex gap-1">
          {#each ["free", "pro"] as p (p)}
            <button
              type="button"
              class="flex-1 rounded border px-1.5 py-0.5 {account.plan === p
                ? 'border-violet-500 text-zinc-100'
                : 'border-zinc-700 hover:border-violet-500'}"
              onclick={() => applyPlan(p as "free" | "pro")}
            >
              {tr(p)}
            </button>
          {/each}
        </div>
      </div>

      <div class="mb-3">
        <span class="mb-1 block">
          {tr("devices")} {account.devices_used} / {account.devices_limit < 0
            ? "∞"
            : account.devices_limit}
        </span>
        <div class="flex gap-1">
          <button
            type="button"
            class="flex-1 rounded border border-zinc-700 px-1.5 py-0.5 hover:border-violet-500"
            onclick={() => setOverrides({ devices_used: 3, devices_limit: 3 })}
          >
            3 / 3
          </button>
          <button
            type="button"
            class="flex-1 rounded border border-zinc-700 px-1.5 py-0.5 hover:border-violet-500"
            onclick={() => setOverrides({ devices_used: 6, devices_limit: 3 })}
          >
            6 / 3
          </button>
          <button
            type="button"
            class="flex-1 rounded border border-zinc-700 px-1.5 py-0.5 hover:border-violet-500"
            onclick={() =>
              debugDeviceLimit.set({ used: 4, limit: 3, plan: "free" })}
          >
            {tr("refused")}
          </button>
        </div>
      </div>

      <div class="mb-3">
        <span class="mb-1 block">{tr("storage status")}</span>
        <div class="flex gap-1">
          {#each ["ok", "purging", "full", "grace"] as st (st)}
            <button
              type="button"
              class="flex-1 rounded border border-zinc-700 px-1 py-0.5 hover:border-violet-500"
              onclick={() =>
                setOverrides({
                  storage_status: st as "ok" | "purging" | "full" | "grace",
                })}
            >
              {tr(st)}
            </button>
          {/each}
        </div>
      </div>

      <div class="mb-3">
        <span class="mb-1 block">{tr("one-year pass (days from the end of its year)")}</span>
        <div class="grid grid-cols-4 gap-1">
          {#each [-60, -20, -1, 3, 24] as d (d)}
            <button
              type="button"
              class="rounded border border-zinc-700 px-1 py-0.5 hover:border-violet-500"
              onclick={() => applyPass(d)}
            >
              {d > 0 ? `+${d}` : d}
            </button>
          {/each}
        </div>
      </div>

      <button
        type="button"
        class="w-full rounded border border-zinc-700 px-2 py-1 hover:border-emerald-500 hover:text-emerald-300"
        onclick={clearOverrides}
      >
        {tr("show reality again")}
      </button>
      {#if $cloudOverrides}
        <p class="mt-2 text-[10px] leading-tight text-amber-400/80">
          {tr("The account on screen is painted over. The service is unaffected.")}
        </p>
      {/if}
    {/if}
    <div class="mt-4 border-t border-white/[0.08] pt-3">
      <span class="mb-2 block font-semibold text-violet-300">{tr("screens")}</span>
      <button
        type="button"
        class="mb-1 w-full rounded border border-zinc-700 px-2 py-1 hover:border-violet-400 hover:text-violet-200"
        onclick={replayTour}
      >
        {tr("replay the tour from the start")}
      </button>
      <button
        type="button"
        class="mb-1 w-full rounded border border-zinc-700 px-2 py-1 hover:border-violet-400 hover:text-violet-200"
        onclick={showWelcome}
      >
        {tr("the welcome window of 2.0")}
      </button>
      <span class="mb-1 block text-zinc-500">{tr("the tour, step")}</span>
      <div class="mb-2 flex gap-1">
        {#each Array.from({ length: TOUR_LENGTH }, (_, k) => k) as k (k)}
          <button
            type="button"
            class="flex-1 rounded border border-zinc-700 py-1 hover:border-violet-400 hover:text-violet-200"
            onclick={() => tourStep(k)}
          >
            {k + 1}
          </button>
        {/each}
      </div>
      <span class="mb-1 block text-zinc-500">{tr("welcome, step by step")}</span>
      <div class="mb-2 grid grid-cols-3 gap-1">
        {#each WIZARD_STEPS as step (step)}
          {@const here = router.location === routeForStep(step)}
          <button
            type="button"
            class="rounded border px-1 py-1 {here
              ? 'border-violet-400 text-violet-200'
              : 'border-zinc-700 hover:border-violet-400 hover:text-violet-200'}"
            onclick={() => previewStep(step)}
          >
            {tr(step)}
          </button>
        {/each}
      </div>
      {#if $wizardPreview}
        <button
          type="button"
          class="mb-2 w-full rounded border border-zinc-700 px-2 py-1 hover:border-emerald-500 hover:text-emerald-300"
          onclick={() => push("/collection")}
        >
          {tr("back to the app")}
        </button>
        <p class="text-[10px] leading-tight text-amber-400/80">
          {tr("Preview: the wizard's buttons only move between steps. Picking a language is real.")}
        </p>
      {/if}
      <span class="mb-1 mt-2 block text-zinc-500">Pro</span>
      <div class="mb-2 grid grid-cols-2 gap-1">
        <button
          type="button"
          class="rounded border border-zinc-700 px-1 py-1 hover:border-violet-400 hover:text-violet-200"
          onclick={() => showPlan("thanks")}
        >
          {tr("welcome to Pro")}
        </button>
        <button
          type="button"
          class="rounded border border-zinc-700 px-1 py-1 hover:border-violet-400 hover:text-violet-200"
          onclick={() => showPlan("farewell")}
        >
          {tr("leaving Pro")}
        </button>
      </div>
      <span class="mb-1 block text-zinc-500">{tr("update screen")}</span>
      <div class="mb-2 grid grid-cols-3 gap-1">
        {#each GATE_FACES as face (face)}
          <button
            type="button"
            class="rounded border px-1 py-1 {$debugUpdateGate === face
              ? 'border-violet-400 text-violet-200'
              : 'border-zinc-700 hover:border-violet-400 hover:text-violet-200'}"
            onclick={() => {
              toApp();
              debugUpdateGate.set(face);
            }}
          >
            {tr(face)}
          </button>
        {/each}
      </div>
      <span class="mb-1 block text-zinc-500">{tr("account and this computer")}</span>
      <div class="mb-2 grid grid-cols-3 gap-1">
        <button
          type="button"
          class="rounded border border-zinc-700 px-1 py-1 hover:border-violet-400 hover:text-violet-200 disabled:opacity-40"
          disabled={!$cloud.account}
          title={$cloud.account ? undefined : tr("needs a signed-in account")}
          onclick={() => {
            toApp();
            previewDeletedAccount(23);
          }}
        >
          {tr("account deleted")}
        </button>
        <button
          type="button"
          class="rounded border border-zinc-700 px-1 py-1 hover:border-violet-400 hover:text-violet-200"
          onclick={() => debugDeviceLimit.set({ used: 4, limit: 3, plan: "free" })}
        >
          {tr("computer not linked")}
        </button>
        <button
          type="button"
          class="rounded border border-zinc-700 px-1 py-1 hover:border-violet-400 hover:text-violet-200"
          onclick={showSampleError}
        >
          {tr("an error")}
        </button>
      </div>
      <span class="mb-1 block text-zinc-500">{tr("sign in by hand")}</span>
      <div class="mb-2 grid grid-cols-2 gap-1">
        {#each [false, true] as failed (failed)}
          <button
            type="button"
            class="rounded border border-zinc-700 px-1 py-1 hover:border-violet-400 hover:text-violet-200"
            onclick={() =>
              manualSignIn.set({
                url: "https://hoard.services/auth/device?preview",
                failed,
                detail: failed ? "debug: the browser did not open" : null,
              })}
          >
            {tr(failed ? "failed" : "link")}
          </button>
        {/each}
      </div>
      <p class="text-[10px] leading-tight text-amber-400/80">
        {tr("Previews: their buttons only close them, nothing is changed for real. Esc closes them too.")}
      </p>
    </div>
    <div class="mt-4 border-t border-white/[0.08] pt-3">
      <span class="mb-2 block font-semibold text-violet-300">{tr("surfaces")}</span>
      {#each SURFACE_SLIDERS as sl (sl.key)}
        <label class="mb-1 flex items-baseline justify-between" for="dbg-s-{sl.key}">
          <span>{tr(sl.label)}</span>
          <span class="text-zinc-100">{tune[sl.key]}</span>
        </label>
        <input
          id="dbg-s-{sl.key}"
          type="range"
          min={sl.min}
          max={sl.max}
          step={sl.step}
          value={tune[sl.key]}
          oninput={(e) => setTune(sl.key, Number((e.currentTarget as HTMLInputElement).value))}
          class="mb-2 w-full accent-violet-500"
        />
      {/each}
      <button
        type="button"
        class="w-full rounded border border-zinc-700 px-2 py-1 hover:border-emerald-500 hover:text-emerald-300"
        onclick={() => applySurfaces(null)}
      >
        {tr("surfaces back to the stylesheet")}
      </button>
    </div>
    <div class="mt-4 border-t border-white/[0.08] pt-3">
      <span class="mb-2 block font-semibold text-violet-300">{tr("perf")}</span>
      <span class="mb-1 block text-zinc-400">{tr("test library")}: {tr("games in the Collection")}</span>
      {@render presets(
        [0, 200, 500, 1000, 2000].map((n) => ({
          label: n === 0 ? tr("as it is") : String(n),
          on: $fakeLibrary === n,
          pick: () => setFakeLibrary(n),
        })),
      )}
      <p class="mb-3 text-[10px] leading-tight text-zinc-500">
        {tr(
          "Fills the Collection up to that many games with doubles of yours, to try a big library. A double is another way into its real game: same cover, and opening it opens the real one, so nothing made up reaches hoardd or the cloud. It stays on after closing the app, until you put it back.",
        )}
      </p>
      {#each PERF_SWITCHES as sw (sw.key)}
        <label class="mb-1 flex items-center gap-2" for="dbg-p-{sw.key}">
          <input
            id="dbg-p-{sw.key}"
            type="checkbox"
            class="accent-violet-500"
            checked={$perfOff[sw.key] === true}
            onchange={(e) => setPerfOff(sw.key, (e.currentTarget as HTMLInputElement).checked)}
          />
          <span>{tr("off:")} {tr(sw.label)}</span>
        </label>
      {/each}
      <div class="my-2 grid grid-cols-2 gap-1">
        <button
          type="button"
          class="rounded border border-zinc-700 px-2 py-1 hover:border-violet-500 hover:text-zinc-100"
          onclick={() => setAllPerfOff(true)}
        >
          {tr("all off")}
        </button>
        <button
          type="button"
          class="rounded border border-zinc-700 px-2 py-1 hover:border-emerald-500 hover:text-emerald-300"
          onclick={() => setAllPerfOff(false)}
        >
          {tr("all on")}
        </button>
      </div>
      <label class="mb-1 flex items-center gap-2" for="dbg-p-meter">
        <input id="dbg-p-meter" type="checkbox" class="accent-violet-500" bind:checked={meter} />
        <span>{tr("fps meter")}</span>
      </label>
      {#if meter}
        <p class="text-zinc-100">{fps} fps · {tr("worst")} {worstMs} ms · {refits} {tr("refits/s")}</p>
      {/if}
    </div>
  </div>
{/if}
