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
   * The controller's other buttons are the ones a console's keyboard gives
   * them, each drawn on its key: left rubs out, top is the space, the bumpers
   * move the caret, the left stick's click is Shift and the menu button is
   * Done. Rubbing out goes on while it is held, on the button or on the key.
   * The arrows go round: Left of the first key is the last of its row.
   *
   * A physical keyboard still types while it is open.
   */
  import { tick } from "svelte";
  import { invoke } from "@tauri-apps/api/core";
  import { _ } from "svelte-i18n";
  import { ArrowBigUp, Delete, Keyboard as KeyboardIcon } from "@lucide/svelte";
  import { navInput, takePad, type PadButton } from "../lib/actions/gamepad";
  import { offerUndo } from "../lib/actions/navUndo";
  import { navFocus, navPopup } from "../lib/actions/spatialNav";
  import {
    caretOf,
    closeKeyboard,
    finishKeyboard,
    keyboardTarget,
    leaveToSystem,
    moveCaret,
    openKeyboard,
    typeInto,
  } from "../lib/stores/keyboard";
  import { toastError } from "../lib/stores/toasts";
  import Glyph from "./Glyph.svelte";
  import { portal } from "./portal";

  const LETTERS = ["1234567890", "qwertyuiop", "asdfghjklñ", "zxcvbnm.:/"];
  const SYMBOLS = ["1234567890", "!@#$%&*()?", "-_=+;'\"<>~", "[]{}\\|^`,."];

  let symbols = $state(false);
  let shift = $state(false);
  let value = $state("");
  let caret = $state(0);
  let panel = $state<HTMLElement>();
  let rub = $state<HTMLElement>();
  let caretEl = $state<HTMLElement>();

  const target = $derived($keyboardTarget);
  const secret = $derived(target instanceof HTMLInputElement && target.type === "password");
  const rows = $derived((symbols ? SYMBOLS : LETTERS).map((r) => [...r]));
  const seen = $derived(secret ? "•".repeat(value.length) : value);
  // On the keys only with a controller in hand: a mouse has no use for them.
  const padInHand = $derived($navInput.kind === "pad" || $navInput.kind === "steam");

  function read() {
    if (!target) return;
    value = target.value;
    caret = caretOf(target);
  }

  $effect(() => {
    const el = target;
    if (!el) return;
    symbols = false;
    shift = false;
    read();
    el.addEventListener("input", read);
    const letGo = takePad(onPad);
    // On the first letter of the middle row: the fewest presses to anywhere.
    void tick().then(() => {
      const start = panel?.querySelector<HTMLElement>('[data-k="a"]') ?? panel?.querySelector<HTMLElement>("button");
      if (start) navFocus(start);
    });
    return () => {
      el.removeEventListener("input", read);
      letGo();
      stopRub();
    };
  });

  // A long line follows the caret: it used to end in dots right where the new
  // letters went.
  $effect(() => {
    void seen;
    void caret;
    caretEl?.scrollIntoView({ block: "nearest", inline: "nearest" });
  });

  function put(text: string | "backspace") {
    if (!target) return;
    typeInto(target, text);
    read();
    if (shift && text !== "backspace") shift = false;
  }

  function step(by: 1 | -1) {
    if (!target) return;
    moveCaret(target, by);
    read();
  }

  function onPad(button: PadButton): boolean | "repeat" {
    switch (button) {
      case "x":
        put("backspace");
        return "repeat";
      case "y":
        put(" ");
        return true;
      case "lb":
      case "rb":
        step(button === "lb" ? -1 : 1);
        return "repeat";
      case "ls":
        if (!symbols) shift = !shift;
        return true;
      case "menu":
        finishKeyboard();
        return true;
      case "a":
        if (!rub || document.activeElement !== rub) return false;
        put("backspace");
        return "repeat";
      default:
        return false;
    }
  }

  // The pointer, or a finger, held on the key: the same pace as the button.
  let rubbing: ReturnType<typeof setTimeout> | undefined;
  function stopRub() {
    clearTimeout(rubbing);
  }
  function holdRub(e: PointerEvent) {
    if (e.button !== 0) return;
    put("backspace");
    const again = () => {
      put("backspace");
      rubbing = setTimeout(again, 83);
    };
    stopRub();
    rubbing = setTimeout(again, 400);
  }

  const shown = (k: string) => (shift && !symbols ? k.toUpperCase() : k);

  /** B by mistake: it comes back on the same field. */
  function dismiss() {
    const el = target;
    closeKeyboard();
    if (el) offerUndo(() => el.isConnected && openKeyboard(el));
  }

  async function system() {
    const el = target;
    closeKeyboard();
    try {
      await invoke("system_keyboard");
      if (el && document.activeElement === el) leaveToSystem(el);
    } catch (e) {
      console.warn("system keyboard:", e);
      toastError($_("console.osk_no_system"));
    }
  }

  /** Past an end of the keys, the other end: of the row, or of the column. */
  function wrap(key: string): HTMLElement | null {
    const at = document.activeElement;
    const lines = [...(panel?.querySelectorAll(".row") ?? [])].map((r) => [
      ...r.querySelectorAll<HTMLButtonElement>("button:not(:disabled)"),
    ]);
    const y = lines.findIndex((l) => l.includes(at as HTMLButtonElement));
    if (y < 0) return null;
    const line = lines[y];
    if (key === "ArrowLeft") return at === line[0] ? line[line.length - 1] : null;
    if (key === "ArrowRight") return at === line[line.length - 1] ? line[0] : null;
    const other = key === "ArrowUp" && y === 0 ? lines[lines.length - 1] : key === "ArrowDown" && y === lines.length - 1 ? lines[0] : null;
    if (!other) return null;
    const middle = (el: Element) => {
      const r = el.getBoundingClientRect();
      return r.left + r.width / 2;
    };
    const x = middle(at as Element);
    return other.reduce((a, b) => (Math.abs(middle(b) - x) < Math.abs(middle(a) - x) ? b : a));
  }

  // A physical keyboard keeps typing: the focus is on a key, not on the field.
  function onKey(e: KeyboardEvent) {
    if (!target || e.ctrlKey || e.metaKey || e.altKey) return;
    if (e.key === "Backspace") {
      e.preventDefault();
      put("backspace");
    } else if (e.key.startsWith("Arrow")) {
      const to = wrap(e.key);
      if (!to) return;
      e.preventDefault();
      navFocus(to);
    } else if (e.key.length === 1) {
      // The space too: left to the button, it pressed the key under the focus.
      e.preventDefault();
      put(e.key);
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
        use:navPopup={dismiss}
        onkeydown={onKey}
      >
        <div class="line" class:empty={!value}>
          {#if value}{seen.slice(0, caret)}<i class="caret" bind:this={caretEl}></i>{seen.slice(caret)}{:else}<i class="caret"
            ></i>{target.placeholder}{/if}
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
            onclick={() => (shift = !shift)}
            >{#if padInHand}<Glyph btn="ls" />{/if}<ArrowBigUp size="1.2em" /></button
          >
          <button type="button" class="k wide" onclick={() => (symbols = !symbols)}>{symbols ? "abc" : "?123"}</button>
          <button type="button" class="k" onclick={() => put("@")}>@</button>
          <button type="button" class="k space" aria-label={$_("console.osk_space")} onclick={() => put(" ")}
            >{#if padInHand}<Glyph btn="y" />{/if}{$_("console.osk_space")}</button
          >
          <button type="button" class="k" onclick={() => put("-")}>-</button>
          <!-- A click with no pointer behind it is Enter, or a screen reader's. -->
          <button
            type="button"
            class="k wide"
            bind:this={rub}
            aria-label={$_("console.osk_backspace")}
            onpointerdown={holdRub}
            onpointerup={stopRub}
            onpointerleave={stopRub}
            onpointercancel={stopRub}
            onclick={(e) => e.detail === 0 && put("backspace")}
            >{#if padInHand}<Glyph btn="x" />{/if}<Delete size="1.2em" /></button
          >
          <button type="button" class="k wide" onclick={system}
            ><KeyboardIcon size="1.1em" />{$_("console.osk_system")}</button
          >
          <button type="button" class="k wide done" onclick={finishKeyboard}
            >{#if padInHand}<Glyph btn="menu" />{/if}{$_("console.osk_done")}</button
          >
        </div>
      </div>
    </div>
  </div>
{/if}
