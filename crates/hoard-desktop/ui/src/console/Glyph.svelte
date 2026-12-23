<script lang="ts">
  /**
   * One controller button, drawn the way the controller in the user's hands
   * names it: A/B on Xbox and the Deck, the shapes on PlayStation, the keys
   * when no controller is driving (`gamepad.ts` tells which). `a` is what
   * confirms and `b` what goes back: the label is that of the physical button
   * doing it, which on a Nintendo controller (A on the right, B at the bottom)
   * depends on the choice in Settings › Controller and keys. `pad` draws the
   * controller's whatever drives: a sample of the controller's own buttons
   * (that same choice) is about the controller even when read by keyboard.
   */
  import { navInput } from "../lib/actions/gamepad";
  import { confirmsRight, familyFor, padConfirm, padGlyphs } from "../lib/stores/padPrefs";

  type Button = "a" | "b" | "lb" | "rb";
  let { btn, pad = false }: { btn: Button; pad?: boolean } = $props();

  const FACES: Record<string, { bottom: string; right: string; lb: string; rb: string }> = {
    xbox: { bottom: "A", right: "B", lb: "LB", rb: "RB" },
    playstation: { bottom: "✕", right: "○", lb: "L1", rb: "R1" },
    nintendo: { bottom: "B", right: "A", lb: "L", rb: "R" },
    steam: { bottom: "A", right: "B", lb: "L1", rb: "R1" },
  };
  const KEYS: Record<Button, string> = { a: "Enter", b: "Esc", lb: "Q", rb: "E" };

  const keys = $derived(!pad && $navInput.kind !== "pad" && $navInput.kind !== "steam");
  const family = $derived(familyFor($padGlyphs, $navInput.family));
  const faces = $derived(FACES[family]);
  const right = $derived(confirmsRight($padConfirm, family));
  const text = $derived(
    keys
      ? KEYS[btn]
      : btn === "lb" || btn === "rb"
        ? faces[btn]
        : (btn === "a") === right
          ? faces.right
          : faces.bottom,
  );
  const shoulder = $derived(btn === "lb" || btn === "rb");
</script>

<span class="cx-gl" class:key={keys} class:sh={!keys && shoulder}>{text}</span>
