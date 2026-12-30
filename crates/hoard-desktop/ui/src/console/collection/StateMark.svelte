<script lang="ts">
  /** The state a game is in, as an icon and a few words: on its cover in the
   *  grid (`tile`), and at the head of its page. */
  import { _ } from "svelte-i18n";
  import {
    AlertTriangle,
    Check,
    Clock,
    Cloud,
    Gamepad2,
    Pause,
    Play,
    Plus,
    Upload,
  } from "@lucide/svelte";
  import { fmtDayAgo, fmtRelativeTime, fmtShortAgo } from "../../lib/utils/format";
  import type { GameState } from "./model";

  let { status, tile = false, now }: { status: GameState; tile?: boolean; now: number } = $props();

  const formatStamp = (at: string, dayOnly?: boolean) => {
    const t = dayOnly
      ? $fmtDayAgo(at, tile, now)
      : tile
        ? $fmtShortAgo(at, now)
        : $fmtRelativeTime(at, now);
    return t.charAt(0).toUpperCase() + t.slice(1);
  };

  const look = $derived.by(() => {
    // On a cover the short forms: "Solo en la nube", "Sin copia aún" and
    // "Falló · reintentando" do not fit a Deck's tile.
    switch (status.kind) {
      case "running":
        return { icon: Play, cls: "st-ok", text: $_("overlay.save_playing") };
      case "uploading":
        return { icon: Upload, cls: "st-ok", text: $_("dashboard.pill_uploading") };
      case "failed":
        return {
          icon: AlertTriangle,
          cls: "st-bad",
          text: status.retrying && !tile ? $_("dashboard.pill_failed_retry") : $_("dashboard.pill_failed"),
        };
      case "paused":
        return { icon: Pause, cls: "st-warn", text: $_("dashboard.paused") };
      case "steam":
        return {
          icon: Cloud,
          cls: "st-cloud",
          text: $_(tile ? "console.steam_cloud_steam" : "console.steam_cloud_only"),
        };
      case "none":
        return { icon: Clock, cls: "st-warn", text: tile ? $_("console.state_no_backup") : $_("dashboard.pill_no_backup") };
      case "ok":
        return {
          icon: status.via === "played" ? Gamepad2 : Check,
          cls: status.via === "played" ? "st-played" : "st-ok",
          text: formatStamp(status.at, status.dayOnly),
        };
      case "cloud":
        return { icon: Cloud, cls: "st-cloud", text: tile ? $_("console.filter_cloud") : $_("library.cloud_only_badge") };
      case "detected":
        return { icon: Plus, cls: "st-det", text: $_("console.state_detected") };
      case "played":
        return {
          icon: Gamepad2,
          cls: "st-played",
          text: status.at ? formatStamp(status.at, status.dayOnly) : "?",
        };
      case "excluded":
        return { icon: Gamepad2, cls: "st-played", text: $_("library.playtime_excluded_badge") };
    }
  });
</script>

{#if tile}
  <span class="cx-stl {look.cls}"><look.icon size="1.05em" /><span>{look.text}</span></span>
{:else}
  <span class="lead {look.cls}"><look.icon size="1.05em" />{look.text}</span>
{/if}
