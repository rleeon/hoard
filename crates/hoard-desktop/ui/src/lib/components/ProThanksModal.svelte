<script lang="ts">
  /**
   * The thank-you for supporting Hoard. It appears once, in the middle of the
   * application, the first time we see the account on Pro after it was not (see
   * `stores/planEvents.ts`).
   *
   * It is not a receipt: Polar sends the receipt. It is the only screen that
   * explains what the user just bought and, this is the important part, **which
   * half stays for ever and which half depends on carrying on paying**. Unlimited
   * devices never come back down even if they cancel (`first_pro_at` is a one-way
   * marker on the server); the 100 GB do go with the subscription.
   * Saying it here, on the day they pay and are in a good mood, is more honest than
   * letting them find out on the day they cancel.
   */
  import { _ } from "svelte-i18n";
  import { Infinity as InfinityIcon, HardDrive } from "@lucide/svelte";

  import Modal from "./Modal.svelte";
  import Button from "./Button.svelte";
  import HeartsMark from "./HeartsMark.svelte";

  type Props = {
    open: boolean;
    onClose: () => void;
  };

  let { open, onClose }: Props = $props();

  type Perk = {
    icon: typeof HardDrive;
    title: string;
    body: string;
    badge: string;
    /** The ones that survive a cancellation are painted green. */
    forever: boolean;
  };

  const perks = $derived<Perk[]>([
    {
      icon: InfinityIcon,
      title: $_("pro_thanks.devices_title"),
      body: $_("pro_thanks.devices_body"),
      badge: $_("pro_thanks.badge_forever"),
      forever: true,
    },
    {
      icon: HardDrive,
      title: $_("pro_thanks.storage_title"),
      body: $_("pro_thanks.storage_body"),
      badge: $_("pro_thanks.badge_with_pro"),
      forever: false,
    },
  ]);
</script>

<Modal {open} {onClose} title={$_("pro_thanks.title")}>
  <div class="cx-mstack">
    <!-- The hearts stay: thanks is the one moment that earns a picture. -->
    <div class="flex flex-col items-center gap-[calc(var(--u)*12)] pb-[calc(var(--u)*6)] text-center">
      <HeartsMark width={172} />
      <p class="max-w-[calc(var(--u)*420)]">{$_("pro_thanks.subtitle")}</p>
    </div>

    {#each perks as perk (perk.title)}
      {@const Icon = perk.icon}
      <div class="cx-row">
        <div class="min-w-0 flex-1">
          <div class="rt flex flex-wrap items-center gap-[calc(var(--u)*8)]">
            <Icon size="1.05em" class="shrink-0" />{perk.title}
            <span class="cx-tag !ml-0">{perk.badge}</span>
          </div>
          <div class="rd">{perk.body}</div>
        </div>
      </div>
    {/each}

    <p class="note">{$_("pro_thanks.footnote")}</p>
  </div>

  {#snippet footer()}
    <Button onclick={onClose}>{$_("pro_thanks.close")}</Button>
  {/snippet}
</Modal>
