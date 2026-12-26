<script lang="ts">
  /**
   * The Hoard-Wrapped card: the same recap, but as an image you can show. A
   * picture, a name, the range's hours in large, a wry phrase based on the
   * most-played game, four bits of trivia, and that game's cover, which gives
   * the whole card its colour (`cardCanvas`, his pick of four, 23-12-2026).
   *
   * Two decisions worth not undoing without thinking:
   *
   * 1. **Everything editable is local.** The picture is a PNG under the app-data dir
   *    and the rest lives in a store on this machine. It is not uploaded, not
   *    synced, and not in the account export. See `cardPrefs`.
   * 2. **What you see IS the canvas that gets saved.** The preview is not an HTML
   *    mock-up resembling the PNG: it is the PNG, drawn at 1x on screen and at 2x
   *    when saving (`cardCanvas`). That way there are no two designs to maintain and
   *    no surprises when sharing.
   *
   * The image carries the brand and `hoard.services` visibly and in the PNG metadata
   * Rust writes: if somebody uploads it anywhere, it goes signed.
   */
  import { onMount } from "svelte";
  import { _, locale } from "svelte-i18n";
  import { open as openDialog } from "@tauri-apps/plugin-dialog";
  import { Camera, ImagePlus, Trash2, Dices, Eye, EyeOff, X, Lock, Loader2 } from "@lucide/svelte";
  import { pickQuote } from "./phrases";
  import {
    cardPrefs,
    cardPhotoUrl,
    hydrateCardPrefs,
    setCardName,
    setCardQuote,
    setCardRange,
    setCardColour,
    setCardQuoteVisible,
    rerollQuote,
    setCardPhotoFromPath,
    clearCardPhoto,
    saveCardToGallery,
    type CardRange,
  } from "./cardPrefs.svelte";
  import {
    paint,
    renderToPng,
    loadImage,
    waitForFonts,
    cssRgb,
    CARD_W,
    CARD_H,
    cardSize,
    coverColour,
    gemColour,
    type CardData,
  } from "./cardCanvas";
  import { coverKey, coverSize, coverUrl } from "../stores/covers";
  import { DEFAULT_GEM_HUE, gemFor, gems } from "../stores/theme";
  import { toastError } from "../stores/toasts";
  import { navPopup } from "../actions/spatialNav";
  import PathText from "../components/PathText.svelte";
  import { portal } from "../../console/portal";
  import { glide } from "../../console/glide";
  import { shortHours } from "../../console/collection/model";
  import { dayKey, yearStats } from "../../console/stats/stats";

  let {
    /** The year on the page the card was opened from. */
    year,
    /** Seconds played per day, `YYYY-MM-DD` to seconds. */
    daysByKey = {},
    /** The per-day, per-game breakdown, so we know what was played in the range. */
    dailyByGame = {},
    /** Slug to Steam app id, for the cover art only. */
    appIdBySlug = {},
    /** Slug to the game's real name, from detection. */
    nameBySlug = {},
    /** The session's name: the one used until you type another. */
    sessionName = "",
    /** Avatar de la cuenta Cloud, si hay. La foto local manda sobre este. */
    sessionAvatar = null,
    /** Partidas guardadas y bytes atesorados, para los datos curiosos. */
    totalGames = 0,
    hoardedBytes = 0,
    onClose,
  }: {
    year: number;
    daysByKey?: Record<string, number>;
    dailyByGame?: Record<string, Record<string, number>>;
    appIdBySlug?: Record<string, number>;
    nameBySlug?: Record<string, string>;
    sessionName?: string;
    sessionAvatar?: string | null;
    totalGames?: number;
    hoardedBytes?: number;
    onClose: () => void;
  } = $props();

  let canvas = $state<HTMLCanvasElement | null>(null);
  let photoImg = $state<HTMLImageElement | null>(null);
  let coverImg = $state<HTMLImageElement | null>(null);
  /** The cover is here, or known to be missing, or taking too long. */
  let coverAsked = $state(false);
  let fontsReady = $state(false);
  let saving = $state(false);
  let busyPhoto = $state(false);

  const prefs = $derived(cardPrefs());
  /** "Last 7 days" says nothing of a year already over: there, the year. */
  const past = $derived(year < new Date().getFullYear());
  const range = $derived<CardRange>(past ? "year" : prefs.range);

  // ---- range to days
  function startOfToday(): Date {
    const d = new Date();
    d.setHours(0, 0, 0, 0);
    return d;
  }

  /** The days inside the range, oldest to today. */
  const rangeDays = $derived.by(() => {
    const today = startOfToday();
    // The year is the calendar's, as on the page behind: its hours and the
    // card's are the same number.
    const last = past ? new Date(year, 11, 31) : today;
    const span =
      range === "week" ? 7 : range === "month" ? 30 : yearStats(daysByKey, year, today).outOf;
    // By calendar date: 24 h steps land on 23:00 the day before once a DST
    // change is in between, and every winter tile showed the wrong day.
    return Array.from({ length: span }, (_, i) => {
      const d = new Date(last.getFullYear(), last.getMonth(), last.getDate() - (span - 1 - i));
      return { date: d, key: dayKey(d), secs: daysByKey[dayKey(d)] || 0 };
    });
  });

  const loc = $derived($locale ?? "en");

  // --- datos curiosos del rango ------------------------------------------
  const facts = $derived.by(() => {
    const days = rangeDays;
    const totalSecs = days.reduce((a, d) => a + d.secs, 0);
    const active = days.filter((d) => d.secs > 0).length;
    let longest = 0;
    let run = 0;
    for (const d of days) {
      if (d.secs > 0) {
        run += 1;
        longest = Math.max(longest, run);
      } else run = 0;
    }
    // The most-played game and the distinct games, within the range.
    const bySlug: Record<string, number> = {};
    for (const d of days) {
      for (const [slug, secs] of Object.entries(dailyByGame[d.key] ?? {})) {
        // What the server lumps together once there are too many games.
        if (slug !== "__other__") bySlug[slug] = (bySlug[slug] ?? 0) + secs;
      }
    }
    let topSlug: string | null = null;
    let topSecs = 0;
    for (const [slug, secs] of Object.entries(bySlug)) {
      if (secs > topSecs) {
        topSecs = secs;
        topSlug = slug;
      }
    }
    return {
      totalSecs,
      active,
      longest,
      played: Object.values(bySlug).filter((s) => s > 0).length,
      topSlug,
      topSecs,
    };
  });

  function prettySlug(slug: string): string {
    return (
      slug
        .split(/[-_]+/)
        .filter(Boolean)
        .map((w) => w.charAt(0).toUpperCase() + w.slice(1))
        .join(" ") || slug
    );
  }

  const topGameName = $derived(
    facts.topSlug ? (nameBySlug[facts.topSlug] ?? prettySlug(facts.topSlug)) : null,
  );

  // ---- colour
  // The most-played game's cover gives it, unless one of the gems was picked.
  const gameColour = $derived((coverImg && coverColour(coverImg)) ?? gemColour(DEFAULT_GEM_HUE));
  const colour = $derived(
    prefs.accentMode === "app" ? gameColour : gemColour(prefs.accentHue ?? DEFAULT_GEM_HUE),
  );
  /** The gem lit among the seven: none for a hue the old slider left, and the
   *  emerald while a game without a cover has nothing else to offer. */
  const pickedGem = $derived(
    prefs.accentMode === "app" ? (coverImg ? null : gemFor(null)?.id) : gemFor(prefs.accentHue)?.id,
  );

  const rangeLabel = $derived(
    range === "week"
      ? $_("wrapped.card_last_7_days")
      : range === "month"
        ? $_("wrapped.card_last_30_days")
        : String(year),
  );

  /** The phrase: the one the user wrote, or the dice's, based on the game. */
  const quote = $derived.by(() => {
    void loc; // el idioma activo forma parte del resultado
    const own = prefs.quote.trim();
    if (own) return own;
    return $_(pickQuote(facts.topSlug, prefs.seed + (facts.topSlug?.length ?? 0)));
  });

  /** The card is made to be shown, so the default name is never the full email
   *  address: when the session only gives us the email, we keep what is before the
   *  at sign. The recap masks the address for a reason. */
  const suggestedName = $derived(sessionName.trim().split("@")[0].trim());

  const displayName = $derived(
    prefs.name.trim() ||
      suggestedName ||
      $_("wrapped.card_player"),
  );

  /** The hours as the page behind writes them, with the unit in full: "688"
   *  and "hours", "45" and "min". */
  const played = $derived.by(() => {
    if (facts.totalSecs <= 0) return { hours: "0", hoursUnit: $_("wrapped.hours") };
    const [hours, unit] = shortHours(facts.totalSecs).split(" ");
    return { hours, hoursUnit: facts.totalSecs >= 3600 ? $_("wrapped.hours") : unit };
  });

  const cardData = $derived<CardData>({
    name: displayName,
    avatar: photoImg,
    quote: prefs.showQuote ? quote : null,
    rangeLabel,
    ...played,
    stats: [
      {
        label: $_("wrapped.card_active_days"),
        value: String(facts.active),
      },
      {
        label: $_("wrapped.card_streak"),
        value: String(facts.longest),
      },
      {
        label: $_("wrapped.card_games"),
        value: String(facts.played || totalGames),
      },
      {
        label: $_("wrapped.card_hoarded"),
        value: cardSize(hoardedBytes),
      },
    ],
    topGame: topGameName
      ? {
          label: topGameName,
          line: (game) =>
            $_("wrapped.card_most_played", { values: { game, hours: shortHours(facts.topSecs) } }),
          cover: coverImg,
        }
      : null,
    colour,
  });

  // ---- images
  // The local picture beats the account's avatar. The remote one is fetched with
  // CORS: if Google does not allow it, the image is dropped before it touches the
  // canvas (drawing it would taint the canvas and the save would fail).
  $effect(() => {
    const local = cardPhotoUrl();
    const remote = sessionAvatar;
    let cancelled = false;
    void (async () => {
      const img = local
        ? await loadImage(local)
        : remote
          ? await loadImage(remote, true)
          : null;
      if (!cancelled) photoImg = img;
    })();
    return () => {
      cancelled = true;
    };
  });

  $effect(() => {
    const slug = facts.topSlug;
    const key = coverKey(slug ? (appIdBySlug[slug] ?? null) : null, slug);
    let cancelled = false;
    // Without the wait the card opens in one colour and turns to another as
    // its cover arrives. A cover still on its way after that is not waited for.
    const patience = setTimeout(() => (coverAsked = true), 600);
    void (async () => {
      if (key == null) {
        if (!cancelled) {
          coverImg = null;
          coverAsked = true;
        }
        return;
      }
      // The card paints at 2x, and the cover stands as tall as it.
      const url = await coverUrl(key, coverSize(CARD_H * 2));
      const img = url ? await loadImage(url) : null;
      if (cancelled) return;
      coverImg = img;
      coverAsked = true;
    })();
    return () => {
      cancelled = true;
      clearTimeout(patience);
    };
  });

  // Repintado: cualquier cambio en los datos vuelve a dibujar la tarjeta.
  $effect(() => {
    if (!canvas || !fontsReady || !coverAsked) return;
    paint(canvas, cardData, 2);
  });

  onMount(() => {
    void hydrateCardPrefs();
    void waitForFonts().then(() => (fontsReady = true));
  });

  async function choosePhoto() {
    if (busyPhoto) return;
    busyPhoto = true;
    try {
      const picked = await openDialog({
        multiple: false,
        directory: false,
        filters: [
          {
            name: $_("wrapped.card_images"),
            extensions: ["jpg", "jpeg", "png", "webp", "gif", "bmp"],
          },
        ],
      });
      if (typeof picked === "string") await setCardPhotoFromPath(picked);
    } catch (e) {
      toastError(String(e));
    } finally {
      busyPhoto = false;
    }
  }

  async function dropPhoto() {
    try {
      await clearCardPhoto();
    } catch (e) {
      toastError(String(e));
    }
  }

  /** Where the last picture went: shown under the card as a path to open. */
  let savedPath = $state<string | null>(null);

  /** "Take the picture": renders at 2x and leaves it in the system gallery. */
  async function shoot() {
    if (saving) return;
    saving = true;
    try {
      const png = renderToPng(cardData, 2);
      savedPath = await saveCardToGallery(png, topGameName);
    } catch (e) {
      toastError(String(e));
    } finally {
      saving = false;
    }
  }

  const RANGES: { key: CardRange; label: string }[] = $derived([
    { key: "week", label: $_("wrapped.card_week") },
    { key: "month", label: $_("wrapped.card_month") },
    { key: "year", label: $_("wrapped.card_year") },
  ]);
</script>

<div use:portal>
  <div class="cx cx-layer">
    <div class="cx-scrim" aria-hidden="true" onclick={onClose}></div>
    <div
      class="cx-dlg cx-carddlg"
      role="dialog"
      aria-modal="true"
      aria-labelledby="card-title"
      tabindex="-1"
      use:navPopup={onClose}
    >
      <header class="cx-mhead">
        <div>
          <h2 id="card-title">{$_("wrapped.card_your_card")}</h2>
          <p class="cx-mdesc lock"><Lock size="0.95em" />{$_("wrapped.card_local_only")}</p>
        </div>
        <button type="button" class="cx-ico" onclick={onClose} aria-label={$_("wrapped.close")}
          ><X size="1.1em" /></button
        >
      </header>

      <div class="cx-cardbody">
        <!-- The preview IS the PNG that gets saved. -->
        <canvas
          bind:this={canvas}
          width={CARD_W * 2}
          height={CARD_H * 2}
          class="cx-cardimg"
          style="aspect-ratio: {CARD_W} / {CARD_H}"
          aria-label="{displayName} · {rangeLabel} · {shortHours(facts.totalSecs)}"
        ></canvas>

        <div class="cx-cardctl">
          <div class="cx-row">
            <div class="rt">{$_("wrapped.card_photo")}</div>
            <!-- Only a real picture: without one, nothing stands in for it. -->
            {#if photoImg}<img class="ph" src={photoImg.src} alt="" />{/if}
            <button type="button" class="cx-btn muted" onclick={choosePhoto} disabled={busyPhoto}>
              {#if busyPhoto}<Loader2 size="1.05em" class="animate-spin" />{:else}<ImagePlus size="1.05em" />{/if}
              {$_("wrapped.card_choose_photo")}
            </button>
            {#if cardPhotoUrl() && photoImg}
              <button
                type="button"
                class="cx-ico"
                onclick={dropPhoto}
                data-tip={$_("wrapped.card_remove")}
                aria-label={$_("wrapped.card_remove")}><Trash2 size="1.05em" /></button
              >
            {/if}
          </div>

          <label class="cx-row">
            <span class="rt">{$_("wrapped.card_name")}</span>
            <input
              type="text"
              class="cx-input"
              value={prefs.name}
              maxlength="40"
              oninput={(e) => setCardName(e.currentTarget.value)}
              placeholder={suggestedName || $_("wrapped.card_player")}
            />
          </label>

          <div class="cx-row">
            <div class="rt">{$_("wrapped.card_line")}</div>
            <input
              type="text"
              class="cx-input"
              value={prefs.quote}
              maxlength="140"
              disabled={!prefs.showQuote}
              oninput={(e) => setCardQuote(e.currentTarget.value)}
              placeholder={quote}
              aria-label={$_("wrapped.card_line")}
            />
            <button
              type="button"
              class="cx-ico"
              onclick={rerollQuote}
              disabled={!prefs.showQuote}
              data-tip={$_("wrapped.card_another_line")}
              aria-label={$_("wrapped.card_another_line")}><Dices size="1.05em" /></button
            >
            <button
              type="button"
              class="cx-ico"
              onclick={() => setCardQuoteVisible(!prefs.showQuote)}
              data-tip={$_(prefs.showQuote ? "wrapped.card_hide_line" : "wrapped.card_show_line")}
              aria-label={$_(prefs.showQuote ? "wrapped.card_hide_line" : "wrapped.card_show_line")}
              >{#if prefs.showQuote}<EyeOff size="1.05em" />{:else}<Eye size="1.05em" />{/if}</button
            >
          </div>

          {#if !past}
            <div class="cx-row">
              <div class="rt">{$_("wrapped.card_what_to_show")}</div>
              <div class="cx-seg" role="group" use:glide>
                {#each RANGES as r (r.key)}
                  <button type="button" aria-pressed={range === r.key} onclick={() => setCardRange(r.key)}
                    >{r.label}</button
                  >
                {/each}
              </div>
            </div>
          {/if}

          <div class="cx-row">
            <div class="rt">{$_("wrapped.card_colour")}</div>
            <div class="cx-carddots" role="group" aria-label={$_("wrapped.card_colour")}>
              <!-- The cover itself, not a dot of its colour: that would look
                   like one more gem. -->
              {#if coverImg}
                <button
                  type="button"
                  class="cover"
                  class:on={prefs.accentMode === "app"}
                  aria-pressed={prefs.accentMode === "app"}
                  data-tip={$_("wrapped.card_colour_cover")}
                  aria-label={$_("wrapped.card_colour_cover")}
                  onclick={() => setCardColour("cover")}><img src={coverImg.src} alt="" /></button
                >
              {/if}
              {#each gems as g (g.id)}
                <button
                  type="button"
                  class:on={pickedGem === g.id}
                  style:--g={cssRgb(gemColour(g.hue ?? DEFAULT_GEM_HUE))}
                  aria-pressed={pickedGem === g.id}
                  data-tip={$_(g.labelKey)}
                  aria-label={$_(g.labelKey)}
                  onclick={() => setCardColour(g.hue)}
                ></button>
              {/each}
            </div>
          </div>
        </div>
      </div>

      <footer class="cx-dlgacts">
        {#if savedPath}
          <span class="cx-cardsaved"
            ><PathText text={$_("wrapped.card_saved_to", { values: { path: savedPath } })} paths={[savedPath]} /></span
          >
        {/if}
        <span class="sp"></span>
        <button type="button" class="cx-btn muted" onclick={onClose}>{$_("common.close")}</button>
        <button type="button" class="cx-btn" onclick={shoot} disabled={saving}>
          {#if saving}<Loader2 size="1.05em" class="animate-spin" />{:else}<Camera size="1.05em" />{/if}
          {$_("wrapped.card_save")}
        </button>
      </footer>
    </div>
  </div>
</div>
