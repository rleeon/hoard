<script lang="ts">
  /**
   * Notifications dropdown, anchored below the bell button (top-right).
   *
   * Shows server + app notifications from the `notifications` store. When
   * empty, displays a clean placeholder. Each notification renders its `body`
   * as safe mini-markdown (see `renderMarkdown` in the store).
   *
   * See `src/lib/stores/notifications.ts` for how to push notifications and
   * how the server sends messages to users.
   */
  import { _ } from "svelte-i18n";
  import { fly } from "svelte/transition";
  import { Bell, X, ExternalLink, ShieldAlert, Info, Star, Heart } from "@lucide/svelte";

  import {
    notifications,
    dismissNotification,
    clearNotifications,
    renderMarkdown,
    type AppNotification,
  } from "../stores/notifications";
  import { notifOpen } from "../stores/panels";
  import { navPopup } from "../actions/spatialNav";

  function relativeTime(at: number): string {
    const seconds = Math.round((Date.now() - at) / 1000);
    if (seconds < 60) return $_("activity.time_just_now");
    const minutes = Math.round(seconds / 60);
    if (minutes < 60)
      return $_("activity.time_minutes_ago", { values: { count: minutes } });
    const hours = Math.round(minutes / 60);
    if (hours < 24)
      return $_("activity.time_hours_ago", { values: { count: hours } });
    const days = Math.floor(hours / 24);
    return $_("history.relative_days", { values: { count: days } });
  }

  const PRIORITY_ICON = {
    high: ShieldAlert,
    normal: Bell,
    low: Info,
  } as const;

  // A button by icon name. `heart` gets the same solid red as the support
  // button on the website, so someone who has seen the site recognises it;
  // `star` stays quiet, because asking for a star is a small favour and
  // shouldn't shout. Anything else, including an icon name this build doesn't
  // know, renders as the neutral button.
  function actionClass(icon?: string): string {
    return icon === "heart" ? "cx-btn heart" : "cx-btn muted";
  }

  // Tick once a second so relative timestamps stay honest.
  let tick = $state(0);
  $effect(() => {
    const id = setInterval(() => {
      if (!document.hidden) tick = tick + 1;
    }, 1000);
    return () => clearInterval(id);
  });
</script>

<div
  class="pinned-panel cx cx-hang fixed right-3 top-14 z-[61] w-[calc(var(--vu,1px)*380)]"
  transition:fly={{ y: -8, duration: 180 }}
  data-nav-hang
  use:navPopup={() => notifOpen.set(false)}
>
  <div class="cx-bell">
    <div class="head">
      <b>{$_("notifications.title")}</b>
      {#if $notifications.length > 0}
        <span class="cx-tag">{$notifications.length}</span>
        <span class="flex-1"></span>
        <button type="button" class="cx-btn ghost" data-nav-danger onclick={clearNotifications}>
          {$_("notifications.clear_all")}
        </button>
      {/if}
    </div>

    {#if $notifications.length === 0}
      <!-- Empty: where server messages and important app notifications will
           appear. See stores/notifications.ts for how to push one. -->
      <div class="empty">
        <b>{$_("notifications.empty")}</b>
        <p class="foot !px-0">{$_("notifications.empty_hint")}</p>
      </div>
    {:else}
      <div class="list">
        {#each $notifications as n (n.id)}
          {@const Icon = PRIORITY_ICON[n.priority]}
          {@const _t = tick}
          <div class="dev" class:high={n.priority === "high"}>
            <div class="ttl">
              <Icon size="1.05em" />
              <span class="min-w-0 flex-1">{n.title}</span>
              <button
                type="button"
                class="cx-ico -my-[calc(var(--u)*4)]"
                onclick={() => dismissNotification(n.id)}
                aria-label={$_("notifications.dismiss")}
              >
                <X size="1em" />
              </button>
            </div>
            <!-- Inline mini-markdown body. {@html} is safe here: renderMarkdown
                 escapes all input before applying formatting, so no raw HTML
                 from the server can execute. -->
            <p class="body">{@html renderMarkdown(n.body)}</p>
            <p class="meta">
              {n.source === "server" ? $_("notifications.from_server") : $_("notifications.from_app")}
              · {relativeTime(n.at)}
            </p>
            <!-- Two buttons is the practical ceiling; they wrap rather than
                 overflow if a message ever sends more. The icon comes across
                 as a NAME and is resolved here: the server never sends markup. -->
            {#if n.actions?.length}
              <div class="acts">
                {#each n.actions as action (action.url)}
                  <a href={action.url} target="_blank" rel="noopener noreferrer" class={actionClass(action.icon)}>
                    {#if action.icon === "star"}
                      <Star size="1em" class="shrink-0" />
                    {:else if action.icon === "heart"}
                      <Heart size="1em" class="shrink-0 fill-current" />
                    {/if}
                    {action.label}
                  </a>
                {/each}
              </div>
            {:else if n.action_url}
              <div class="acts">
                <a href={n.action_url} target="_blank" rel="noopener noreferrer" class="cx-btn muted">
                  {n.action_label ?? $_("notifications.open")}
                  <ExternalLink size="1em" />
                </a>
              </div>
            {/if}
          </div>
        {/each}
      </div>
    {/if}
  </div>
</div>
