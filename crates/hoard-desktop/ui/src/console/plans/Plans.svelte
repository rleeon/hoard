<script lang="ts">
  /**
   * Free against Pro, in the console, with the copy and numbers of the site's
   * /pricing (the old `routes/Pricing.svelte` stays routable, nothing links it).
   *
   * The page leads with what decides the plan, how big each game is, because
   * every paying customer so far paid for a game over Free's per-game cap. The
   * payment form only opens from Continue, after the comparison: from 03-10 to
   * 13-10 an Upgrade button that opened it straight away made 30 checkouts with
   * nobody paying. People were asking what Pro is.
   *
   * What the old page told on hover (the tax, the devices) is written out
   * here: a controller has no pointer to hover with. B goes back to wherever
   * the page was opened from, the setup included.
   */
  import { _, locale } from "svelte-i18n";
  import { pop } from "svelte-spa-router";
  import { ArrowLeft, ArrowRight, Check, LockOpen, Minus, Receipt } from "@lucide/svelte";
  import { cloud, openExternal, openUpgradePage } from "../../lib/stores/cloud";
  import { track } from "../../lib/stores/telemetry";
  import { FUNDING } from "../../lib/funding";
  import { PLANS, formatSaveSize, formatSaveSizeRange, formatStorage, type BillingCycle } from "../../lib/plans";
  import { glide } from "../glide";

  let cycle = $state<BillingCycle>("monthly");
  let opening = $state(false);

  const plan = $derived($cloud.account?.plan ?? null);
  // Someone on a pass is Pro and still has something to buy here: the next
  // year, which picks up where the current one ends.
  const onPass = $derived($cloud.account?.subscription_interval === "once");
  const canBuy = $derived(plan !== "pro" || (onPass && cycle === "once"));

  const CYCLES = [
    { id: "monthly", key: "pricing.toggle_monthly" },
    { id: "yearly", key: "pricing.toggle_yearly" },
    { id: "once", key: "pricing.toggle_once" },
  ] as const;

  const pro = $derived(
    cycle === "monthly"
      ? { price: PLANS.pro.priceMonthly, suffix: "pricing.per_month", billed: "pricing.billed_monthly" }
      : cycle === "yearly"
        ? { price: PLANS.pro.priceYearly, suffix: "pricing.per_year", billed: "pricing.billed_yearly" }
        : { price: PLANS.pro.priceOnce, suffix: "pricing.per_once", billed: "pricing.billed_once" },
  );
  const proPrice = $derived(`${pro.price.toLocaleString($locale ?? undefined, { minimumFractionDigits: 2 })} €`);

  // Creating the checkout is a round trip through our server to Polar, a second
  // or two with nothing on screen. Without the lock people pressed again, and
  // every press is another checkout.
  async function continueToPayment() {
    if (opening) return;
    opening = true;
    const interval = cycle === "once" ? "once" : cycle === "yearly" ? "year" : "month";
    track("pricing.continue", { interval });
    try {
      await openUpgradePage("pro", interval);
    } finally {
      opening = false;
    }
  }

  const sizes = {
    perSave: formatSaveSize("free"),
    total: formatStorage("free"),
    proPerSave: formatSaveSize("pro"),
    proTotal: formatStorage("pro"),
  };

  const bands = $derived([
    { label: "pricing.band_small_label", note: $_("pricing.band_small_note"), verdict: "pricing.band_small_verdict", pro: false },
    { label: "pricing.band_mid_label", note: $_("pricing.band_mid_note"), verdict: "pricing.band_mid_verdict", pro: false },
    {
      label: "pricing.band_big_label",
      note: $_("pricing.band_big_note", { values: sizes }),
      verdict: "pricing.band_big_verdict",
      pro: true,
    },
  ]);

  type Cell = string | boolean;
  const rows: { label: string; tip?: string; free: Cell; pro: Cell }[] = $derived([
    { label: $_("pricing.row_storage"), free: formatStorage("free"), pro: formatStorage("pro") },
    { label: $_("pricing.row_save_size"), free: formatSaveSizeRange("free"), pro: formatSaveSizeRange("pro") },
    {
      label: $_("pricing.row_devices"),
      tip: $_("pricing.devices_tip"),
      free: String(PLANS.free.devices),
      pro: $_("pricing.val_unlimited"),
    },
    { label: $_("pricing.row_history"), free: true, pro: true },
    { label: $_("pricing.row_sync"), free: true, pro: true },
    { label: $_("pricing.row_export"), free: true, pro: true },
    { label: $_("pricing.compare_selfhost"), free: true, pro: true },
  ]);

  const money = $derived({
    perUser: FUNDING.perUserEur.toLocaleString($locale ?? undefined, {
      style: "currency",
      currency: "EUR",
      maximumFractionDigits: 4,
    }),
    covers: FUNDING.proCoversFree.join("–"),
    price: PLANS.pro.priceMonthly.toLocaleString($locale ?? undefined, { style: "currency", currency: "EUR" }),
  });

  const notes = [
    { icon: LockOpen, title: "pricing.note_cancel_title", body: "pricing.note_cancel_body" },
    { icon: Receipt, title: "pricing.note_mor_title", body: "pricing.note_mor_body" },
    { icon: Check, title: "pricing.note_lockin_title", body: "pricing.note_lockin_body" },
  ];

  let page = $state<HTMLElement>();
  $effect(() => {
    const el = page;
    if (!el) return;
    el.addEventListener("keydown", onKey);
    return () => el.removeEventListener("keydown", onKey);
  });

  function onKey(e: KeyboardEvent) {
    if (e.key !== "Escape" || e.defaultPrevented) return;
    if ((e.target as HTMLElement).closest('[role="dialog"], [data-nav-popup]')) return;
    e.preventDefault();
    pop();
  }
</script>

<div
  class="cx-page scroll cx-plans"
  data-nav-region
  role="region"
  aria-label={$_("pricing.title")}
  data-back="console.hint_back"
  bind:this={page}
>
  <header class="cx-sthead">
    <button type="button" class="cx-btn muted" data-nav-start onclick={() => pop()}
      ><ArrowLeft size="1.05em" />{$_("common.back")}</button
    >
  </header>
  <h1>{$_("pricing.title")}</h1>
  <p class="lead">{$_("pricing.subtitle", { values: sizes })}</p>

  <div class="cx-grp">{$_("console.plans_fit")}</div>
  {#each bands as b (b.label)}
    <div class="cx-row">
      <div>
        <div class="rt" class:acc={b.pro}>{$_(b.label)}</div>
        <div class="rd">{b.note}</div>
      </div>
      <div class="rc"><span class="verdict" class:acc={b.pro}>{$_(b.verdict)}</span></div>
    </div>
  {/each}
  <p class="note">{$_("pricing.bands_note")}</p>

  <div class="cycle">
    <div class="cx-seg" role="group" use:glide>
      {#each CYCLES as c (c.id)}
        <button type="button" aria-pressed={cycle === c.id} onclick={() => (cycle = c.id)}>{$_(c.key)}</button>
      {/each}
    </div>
    <span class="badge" class:dim={cycle === "monthly"}>{$_("pricing.yearly_badge")}</span>
  </div>

  <div class="cx-ptable" role="table">
    <div class="head" role="row">
      <div role="columnheader"></div>
      <div class="col" role="columnheader">
        <h2>Free</h2>
        <b>0 €</b>
        <span>{$_("pricing.free_forever")}</span>
        {#if plan === "free"}<span class="now">{$_("pricing.cta_current")}</span>{/if}
      </div>
      <div class="col pro" role="columnheader">
        <h2>Pro</h2>
        <b>{proPrice}<small>{$_(pro.suffix)}</small></b>
        <span>{$_(pro.billed)}</span>
        <span>{$_("pricing.tax_note")}. {$_("pricing.tax_tip")}</span>
        {#if !canBuy}
          <span class="now acc">{$_("pricing.cta_current")}</span>
        {:else}
          <button type="button" class="cx-btn" disabled={opening} onclick={continueToPayment}
            >{$_("common.continue")}<ArrowRight size="1.05em" /></button
          >
        {/if}
      </div>
    </div>
    {#each rows as r (r.label)}
      <div class="line" role="row">
        <div role="rowheader">
          {r.label}
          {#if r.tip}<span class="tip">{r.tip}</span>{/if}
        </div>
        {#each [r.free, r.pro] as v, i (i)}
          <div class="val" class:pro={i === 1} role="cell">
            {#if typeof v === "boolean"}
              {#if v}<Check size="1.1em" />{:else}<Minus size="1.1em" />{/if}
            {:else}{v}{/if}
          </div>
        {/each}
      </div>
    {/each}
  </div>

  <div class="cx-grp">{$_("pricing.money_title")}</div>
  <p class="body">{$_("pricing.money_lead")}</p>
  <div class="cx-stcards money">
    <div>
      <b>{money.perUser}</b>
      <span>{$_("pricing.money_per_user")}</span>
    </div>
    <div>
      <b>{money.covers}</b>
      <span>{$_("pricing.money_covers")}</span>
      <span>{$_("pricing.money_covers_note")}</span>
    </div>
  </div>
  <p class="body">{$_("pricing.money_donations")}</p>
  <p class="body">{$_("pricing.money_price", { values: { price: money.price } })}</p>
  <div class="cx-row">
    <div>
      <div class="rt">{$_("pricing.money_link")}</div>
      <div class="rd">{$_("pricing.money_updated")}</div>
    </div>
    <div class="rc">
      <button type="button" class="cx-btn muted" data-tip={$_("tip.funding_open")} onclick={() => openExternal(FUNDING.url)}
        >{$_("console.open_link")}<ArrowRight size="1.05em" /></button
      >
    </div>
  </div>

  <div class="notes">
    {#each notes as n (n.title)}
      <div>
        <n.icon size="1.2em" />
        <h3>{$_(n.title)}</h3>
        <p>{$_(n.body)}</p>
      </div>
    {/each}
  </div>
</div>
