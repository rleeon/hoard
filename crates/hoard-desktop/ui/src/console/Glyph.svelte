<script lang="ts">
  /**
   * One controller button, drawn the way the controller in the user's hands
   * names it: A/B on Xbox and the Deck, the shapes on PlayStation, the keys
   * when no controller is driving (`gamepad.ts` tells which). The shapes are
   * drawn, not typed: no font of ours has them, and each system's own came out
   * at its own size, the circle a dot. `x` and `y` are the left and the top
   * one, `ls` the left stick's click, `menu` Options or Start. `a` is what
   * confirms and `b` what goes back: the label is that of the physical button
   * doing it, which on a Nintendo controller (A on the right, B at the bottom)
   * depends on the choice in Settings › Controller and keys. `pad` draws the
   * controller's whatever drives: a sample of the controller's own buttons
   * (that same choice) is about the controller even when read by keyboard.
   */
  import { navInput } from "../lib/actions/gamepad";
  import { confirmsRight, familyFor, padConfirm, padGlyphs } from "../lib/stores/padPrefs";

  type Button = "a" | "b" | "x" | "y" | "lb" | "rb" | "ls" | "menu";
  let { btn, pad = false }: { btn: Button; pad?: boolean } = $props();

  type Face = { bottom: string; right: string; x: string; y: string; lb: string; rb: string; ls: string; menu: string };
  const FACES: Record<string, Face> = {
    xbox: { bottom: "A", right: "B", x: "X", y: "Y", lb: "LB", rb: "RB", ls: "LS", menu: "☰" },
    playstation: { bottom: "✕", right: "○", x: "□", y: "△", lb: "L1", rb: "R1", ls: "L3", menu: "☰" },
    nintendo: { bottom: "B", right: "A", x: "Y", y: "X", lb: "L", rb: "R", ls: "LS", menu: "+" },
    steam: { bottom: "A", right: "B", x: "X", y: "Y", lb: "L1", rb: "R1", ls: "L3", menu: "☰" },
  };
  const KEYS: Partial<Record<Button, string>> = { a: "Enter", b: "Esc", y: "Ctrl Z", lb: "Q", rb: "E" };
  /** The ones no font draws alike, in a 24 x 24 box. */
  const SHAPES: Record<string, string> = {
    "✕": "M6 6 18 18 M18 6 6 18",
    "○": "M12 4.5a7.5 7.5 0 1 0 0 15a7.5 7.5 0 1 0 0-15z",
    "□": "M5.5 5.5h13v13h-13z",
    "△": "M12 4.5 20 18.5H4z",
    "☰": "M5 7h14 M5 12h14 M5 17h14",
  };

  const keys = $derived(!pad && $navInput.kind !== "pad" && $navInput.kind !== "steam");
  const family = $derived(familyFor($padGlyphs, $navInput.family));
  const faces = $derived(FACES[family]);
  const right = $derived(confirmsRight($padConfirm, family));
  const text = $derived(
    keys
      ? (KEYS[btn] ?? "")
      : btn !== "a" && btn !== "b"
        ? faces[btn]
        : (btn === "a") === right
          ? faces.right
          : faces.bottom,
  );
  const shoulder = $derived(btn === "lb" || btn === "rb" || btn === "ls");
  const shape = $derived(SHAPES[text]);
</script>

<span class="cx-gl" class:key={keys} class:sh={!keys && shoulder}
  >{#if shape}<svg viewBox="0 0 24 24" aria-hidden="true"><path d={shape} /></svg>{:else}{text}{/if}</span
>
