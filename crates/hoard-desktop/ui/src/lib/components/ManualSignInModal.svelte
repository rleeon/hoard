<script lang="ts">
  /**
   * The sign-in link, to finish by hand. Shown when the system could not open a
   * browser, or when one was "opened" and the sign-in never came back: on
   * DroidDeck (#115) `xdg-open` worked from a terminal and not from the app, and
   * the button simply did nothing.
   *
   * The link carries the loopback port and the nonce of the attempt in flight,
   * so it only completes on this device and while that listener is up (30 min).
   */
  import { _ } from "svelte-i18n";
  import { Copy } from "@lucide/svelte";

  import Modal from "./Modal.svelte";
  import Button from "./Button.svelte";
  import { toastError, toastSuccess } from "../stores/toasts";

  type Props = {
    url: string | null;
    failed: boolean;
    detail: string | null;
    onClose: () => void;
  };

  let { url, failed, detail, onClose }: Props = $props();

  async function copy() {
    if (!url) return;
    try {
      await navigator.clipboard.writeText(url);
      toastSuccess($_("signin_manual.copied"));
    } catch (e) {
      toastError(typeof e === "string" ? e : (e as Error).message);
    }
  }
</script>

<Modal
  open={url !== null}
  title={$_(failed ? "signin_manual.title_failed" : "signin_manual.title_slow")}
  description={$_(failed ? "signin_manual.body_failed" : "signin_manual.body_slow")}
  {onClose}
>
  <div class="cx-mstack">
    <ol>
      <li>{$_("signin_manual.step_copy")}</li>
      <li>{$_("signin_manual.step_paste")}</li>
      <li>{$_("signin_manual.step_back")}</li>
    </ol>
    <div class="flex items-center gap-[calc(var(--u)*10)]">
      <div class="cx-code min-w-0 flex-1">{url}</div>
      <Button onclick={copy}>
        <Copy size="1.05em" />
        {$_("signin_manual.copy")}
      </Button>
    </div>
    <p class="note">{$_("signin_manual.expiry")}</p>
    <p class="note">
      {$_("signin_manual.cli")}
      <code>hoard login</code>
    </p>
    {#if failed && detail}
      <p class="note">{$_("signin_manual.detail", { values: { detail } })}</p>
    {/if}
  </div>

  {#snippet footer()}
    <Button variant="muted" onclick={onClose}>
      {$_("signin_manual.close")}
    </Button>
  {/snippet}
</Modal>
