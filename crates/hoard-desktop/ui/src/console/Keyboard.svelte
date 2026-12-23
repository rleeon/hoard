<script lang="ts">
  /**
   * The on-screen keyboard a controller gets when A is pressed on a text field
   * (`stores/keyboard.ts` decides when). It types into that field at its caret;
   * a line on top repeats what the field holds, since the keyboard may cover
   * it, with a password's letters hidden. The arrows move between keys and A
   * presses one; B, or Done, closes it and puts the focus back on the field.
   * "System" closes it and opens the system's keyboard instead (Steam's, or
   * Windows' touch keyboard), for whoever prefers that one.
   *
   * A physical keyboard still types while it is open.
   */
  import { tick } from "svelte";
  import { invoke } from "@tauri-apps/api/core";
  import { _ } from "svelte-i18n";
  import { ArrowBigUp, Delete, Keyboard as KeyboardIcon } from "@lucide/svelte";
  import { navFocus, navPopup } from "../lib/actions/spatialNav";
  import { closeKeyboard, finishKeyboard, keyboardTarget, typeInto } from "../lib/stores/keyboard";
  import { toastError } from "../lib/stores/toasts";
  import { portal } from "./portal";

  const LETTERS = ["1234567890", "qwertyuiop", "asdfghjklñ", "zxcvbnm.:/"];
  const SYMBOLS = ["1234567890", "!@#$%&*()?", "-_=+;'\"<>~", "[]{}\\|^`,."];

  let symbols = $state(false);
  let shift = $state(false);
  let value = $state("");
  let panel = $state<HTMLElement>();

  const target = $derived($keyboardTarget);
  const secret = $derived(target instanceof HTMLInputElement && target.type === "password");
  const rows = $derived((symbols ? SYMBOLS : LETTERS).map((r) => [...r]));

  $effect(() => {
    const el = target;
    if (!el) return;
    symbols = false;
    shift = false;
    value = el.value;
    const sync = () => (value = el.value);
    el.addEventListener("input", sync);
    // On the first letter of the middle row: the fewest presses to anywhere.
    void tick().then(() => {
      const start = panel?.querySelector<HTMLElement>('[data-k="a"]') ?? panel?.querySelector<HTMLElement>("button");
      if (start) navFocus(start);
    });
    return () => el.removeEventListener("input", sync);
  });

  function put(text: string | "backspace") {
    if (!target) return;
    typeInto(target, text);
    if (shift && text !== "backspace") shift = false;
  }

  const shown = (k: string) => (shift && !symbols ? k.toUpperCase() : k);

  async function system() {
    closeKeyboard();
    try {
      await invoke("system_keyboard");
    } catch (e) {
      console.warn("system keyboard:", e);
      toastError($_("console.osk_no_system"));
    }
  }

  // A physical keyboard keeps typing: the focus is on a key, not on the field.
  function onKey(e: KeyboardEvent) {
    if (!target || e.ctrlKey || e.metaKey || e.altKey) return;
    if (e.key === "Backspace") {
      e.preventDefault();
      put("backspace");
    } else if (e.key.length === 1 && e.key !== " ") {
      e.preventDefault();
      typeInto(target, e.key);
    }
  }
</script>

{#if target}
  <div use:portal>
    <div class="cx cx-layer cx-osklayer">
      <div
        class="cx-osk"
        role="dialog"
        aria-modal="true"
        aria-label={$_("console.osk_title")}
        tabindex="-1"
        bind:this={panel}
        use:navPopup={closeKeyboard}
        onkeydown={onKey}
      >
        <div class="line" class:empty={!value}>
          {#if value}{secret ? "•".repeat(value.length) : value}{:else}{target.placeholder}{/if}
        </div>
        {#each rows as row, r (r)}
          <div class="row">
            {#each row as k (k)}
              <button type="button" class="k" data-k={k} data-nav-start={k === "a" ? "" : undefined} onclick={() => put(shown(k))}>{shown(k)}</button>
            {/each}
          </div>
        {/each}
        <div class="row">
          <button
            type="button"
            class="k wide"
            aria-pressed={shift}
            aria-label={$_("console.osk_shift")}
            disabled={symbols}
            onclick={() => (shift = !shift)}><ArrowBigUp size="1.2em" /></button
          >
          <button type="button" class="k wide" onclick={() => (symbols = !symbols)}>{symbols ? "abc" : "?123"}</button>
          <button type="button" class="k" onclick={() => put("@")}>@</button>
          <button type="button" class="k space" aria-label={$_("console.osk_space")} onclick={() => put(" ")}
            >{$_("console.osk_space")}</button
          >
          <button type="button" class="k" onclick={() => put("-")}>-</button>
          <button type="button" class="k wide" aria-label={$_("console.osk_backspace")} onclick={() => put("backspace")}
            ><Delete size="1.2em" /></button
          >
          <button type="button" class="k wide" onclick={system}
            ><KeyboardIcon size="1.1em" />{$_("console.osk_system")}</button
          >
          <button type="button" class="k wide done" onclick={finishKeyboard}>{$_("console.osk_done")}</button>
        </div>
      </div>
    </div>
  </div>
{/if}
