<script lang="ts">
  /** The latest notices, under the switches: what Hoard said and nobody was
   *  there to read. The service keeps them and writes them, so they are the same
   *  with the app closed; here they are only filtered. Backups and games start
   *  hidden, or they would be the whole table. */
  import { onMount } from "svelte";
  import { listen } from "@tauri-apps/api/event";
  import { open as openDialog } from "@tauri-apps/plugin-dialog";
  import { _ } from "svelte-i18n";
  import * as api from "../../lib/api";
  import type { NoticeRow, NoticeTopic } from "../../lib/api";
  import { gameTitle } from "../../lib/stores/gameNames";
  import { toastError, toastSuccess } from "../../lib/stores/toasts";
  import { dayKey, fmtDay, fmtTime } from "../../lib/utils/format";
  import { openGame } from "../collection/open";
  import { errorText } from "./prefs";

  const TOPICS: NoticeTopic[] = ["ai", "folders", "problems", "backups", "restores", "games", "updates"];
  const PAGE = 20;
  const HIDDEN_KEY = "hoard-console-notices-hidden";

  /** `null` while there is nothing to show: not read yet, or a service from
   *  before the list. */
  let rows = $state<NoticeRow[] | null>(null);
  let hidden = $state<NoticeTopic[]>(readHidden());
  let shown = $state(PAGE);
  let busy = $state(false);

  function readHidden(): NoticeTopic[] {
    try {
      const kept: unknown = JSON.parse(localStorage.getItem(HIDDEN_KEY) ?? "null");
      if (Array.isArray(kept)) return TOPICS.filter((t) => kept.includes(t));
    } catch {
      /* the usual two */
    }
    return ["backups", "games"];
  }

  async function read() {
    try {
      rows = await api.noticeLog();
    } catch (e) {
      console.warn("notice log:", e);
    }
  }

  onMount(() => {
    void read();
    const heard = listen("agent://notice-log", () => void read());
    return () => void heard.then((stop) => stop());
  });

  const counts = $derived(
    TOPICS.map((topic) => ({ topic, count: rows?.filter((r) => r.topic === topic).length ?? 0 })).filter(
      (c) => c.count > 0,
    ),
  );
  const wanted = $derived((rows ?? []).filter((r) => !hidden.includes(r.topic)));

  function toggle(topic: NoticeTopic) {
    hidden = hidden.includes(topic) ? hidden.filter((t) => t !== topic) : [...hidden, topic];
    shown = PAGE;
    try {
      localStorage.setItem(HIDDEN_KEY, JSON.stringify(hidden));
    } catch {
      /* best-effort */
    }
  }

  function gameOf(r: NoticeRow): string {
    if (!r.game_slug) return r.name || "Hoard";
    const title = $gameTitle(r.game_slug);
    return r.label ? `${title} (${r.label})` : title;
  }

  function when(at: string): string {
    const time = $fmtTime(at);
    return dayKey(at) === dayKey(Date.now()) ? time : `${$fmtDay(at, Date.now(), true)}, ${time}`;
  }

  async function run(work: () => Promise<string | undefined>) {
    if (busy) return;
    busy = true;
    try {
      const done = await work();
      if (done) toastSuccess(done);
      await read();
    } catch (e) {
      toastError(errorText(e));
    } finally {
      busy = false;
    }
  }

  function act(r: NoticeRow) {
    const name = gameOf(r);
    switch (r.action) {
      case "track_again":
        return run(async () => {
          await api.undoNotice(r.id);
          return $_("notices.tracked_toast", { values: { name } });
        });
      case "pick_folder":
        return run(async () => {
          const picked = await openDialog({ directory: true, multiple: false, title: name });
          if (typeof picked !== "string" || !r.save_id) return;
          await api.setSaveLocalPath(r.save_id, picked);
          return $_("folderkind.used", { values: { folder: picked } });
        });
      case "see_version":
        return r.game_slug && openGame(r.game_slug, "versions");
      case "open_game":
        return r.game_slug && openGame(r.game_slug);
    }
  }
</script>

{#if rows}
  <div class="cx-row log">
    <div class="hd">
      <div>
        <div class="rt">{$_("notices.title")}</div>
        <div class="rd">{$_("notices.desc")}</div>
      </div>
      {#if rows.length}
        <button
          type="button"
          class="cx-btn ghost"
          disabled={busy}
          data-tip={$_("tip.notices_clear")}
          onclick={() =>
            run(async () => {
              await api.clearNoticeLog();
              return undefined;
            })}>{$_("notices.clear")}</button
        >
      {/if}
    </div>
    {#if counts.length > 1}
      <div class="chips">
        {#each counts as c (c.topic)}
          <button
            type="button"
            class="cx-chip"
            aria-pressed={!hidden.includes(c.topic)}
            data-tip={$_(hidden.includes(c.topic) ? "tip.notices_show" : "tip.notices_hide")}
            onclick={() => toggle(c.topic)}>{$_(`notices.topic_${c.topic}`)} <span class="c">{c.count}</span></button
          >
        {/each}
      </div>
    {/if}
    {#if wanted.length}
      <table>
        <colgroup><col class="c-when" /><col class="c-game" /><col /><col class="c-act" /></colgroup>
        <thead>
          <tr>
            <th>{$_("notices.col_when")}</th>
            <th>{$_("notices.col_game")}</th>
            <th>{$_("notices.col_what")}</th>
            <th></th>
          </tr>
        </thead>
        <tbody>
          {#each wanted.slice(0, shown) as r (r.id)}
            <tr>
              <td class="when">{when(r.at)}</td>
              <td class="nm">{gameOf(r)}</td>
              <td
                ><span class="dot" class:ai={r.topic === "ai"} class:warn={r.level === "warn"} class:bad={r.level === "error"}
                ></span>{r.title}{#if r.detail}<div class="sub">{r.detail}</div>{/if}</td
              >
              <td class="act">
                {#if r.action}
                  <button
                    type="button"
                    class="cx-btn muted"
                    disabled={busy}
                    data-tip={r.action === "track_again" ? $_("tip.notices_track_again") : undefined}
                    onclick={() => act(r)}>{$_(`notices.${r.action}`)}</button
                  >
                {/if}
              </td>
            </tr>
          {/each}
        </tbody>
      </table>
      {#if wanted.length > shown}
        <div class="more">
          <button type="button" class="cx-btn ghost" onclick={() => (shown += PAGE)}>{$_("activity.show_more")}</button>
        </div>
      {/if}
    {:else}
      <div class="none">{$_(rows.length ? "notices.none_filtered" : "notices.empty")}</div>
    {/if}
  </div>
{/if}

<style>
  .log {
    display: block;
    padding: calc(var(--u) * 18) calc(var(--u) * 20) calc(var(--u) * 10) calc(var(--u) * 24);
  }
  .hd {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: calc(var(--u) * 18);
    margin-bottom: calc(var(--u) * 12);
  }
  .chips {
    display: flex;
    flex-wrap: wrap;
    gap: calc(var(--u) * 6);
    margin-bottom: calc(var(--u) * 8);
  }
  table {
    width: 100%;
    border-collapse: collapse;
    table-layout: fixed;
  }
  .c-when {
    width: calc(var(--u) * 132);
  }
  .c-game {
    width: 22%;
  }
  .c-act {
    width: calc(var(--u) * 172);
  }
  th {
    text-align: left;
    color: var(--ink3);
    font-size: calc(var(--u) * 12);
    font-weight: 800;
    letter-spacing: 0.06em;
    text-transform: uppercase;
    padding: calc(var(--u) * 8) calc(var(--u) * 12) calc(var(--u) * 8) 0;
  }
  td {
    padding: calc(var(--u) * 9) calc(var(--u) * 12) calc(var(--u) * 9) 0;
    border-top: 1px solid var(--line);
    font-weight: 650;
    font-size: calc(var(--u) * 14);
    color: var(--ink2);
    overflow-wrap: anywhere;
  }
  td.nm {
    color: var(--ink);
    font-weight: 850;
  }
  td.when {
    color: var(--ink3);
    font-variant-numeric: tabular-nums;
  }
  td.act {
    text-align: right;
    padding-right: 0;
  }
  td.act .cx-btn {
    min-height: calc(var(--u) * 30);
    padding: calc(var(--u) * 5) calc(var(--u) * 12);
    font-size: calc(var(--u) * 12.5);
  }
  .sub {
    color: var(--ink3);
    font-size: calc(var(--u) * 12.5);
    margin-top: calc(var(--u) * 2);
  }
  .dot {
    display: inline-block;
    width: calc(var(--u) * 8);
    height: calc(var(--u) * 8);
    border-radius: 99px;
    margin-right: calc(var(--u) * 9);
    background: var(--ink3);
    vertical-align: middle;
  }
  .dot.warn {
    background: var(--warn);
  }
  .dot.bad {
    background: var(--red);
  }
  .dot.ai {
    background: var(--acc);
  }
  .none {
    color: var(--ink3);
    padding: calc(var(--u) * 18) 0;
    border-top: 1px solid var(--line);
  }
  .more {
    display: flex;
    justify-content: center;
    padding: calc(var(--u) * 10) 0 calc(var(--u) * 4);
  }
</style>
