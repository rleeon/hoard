<script lang="ts">
  /** Controller and keys: the labels the hints show and which face button
   *  confirms. Both are about the controller on this device (`padPrefs`). */
  import { _ } from "svelte-i18n";
  import {
    CONFIRM_CHOICES,
    GLYPH_CHOICES,
    padConfirm,
    padGlyphs,
    type ConfirmChoice,
    type GlyphChoice,
  } from "../../lib/stores/padPrefs";
  import Glyph from "../Glyph.svelte";
  import Stepper from "./Stepper.svelte";

  // Platform names stay as they are in every language.
  const GLYPH_NAME: Record<GlyphChoice, string> = {
    auto: "",
    xbox: "Xbox",
    playstation: "PlayStation",
    nintendo: "Nintendo",
    steam: "Steam Deck",
  };
  const glyphLabel = (g: GlyphChoice) => (g === "auto" ? $_("console.pad_auto") : GLYPH_NAME[g]);
  const confirmLabel = (c: ConfirmChoice) =>
    c === "auto" ? $_("console.pad_auto") : c === "bottom" ? $_("console.pad_bottom") : $_("console.pad_right");
</script>

<div class="cx-row" data-tip={$_("tip.pad_glyphs")}>
  <div>
    <div class="rt">{$_("console.pad_glyphs")}</div>
    <div class="rd">{$_("console.pad_glyphs_desc")}</div>
  </div>
  <div class="rc">
    <Stepper value={$padGlyphs} options={[...GLYPH_CHOICES]} label={glyphLabel} onchange={(v) => padGlyphs.set(v)} />
  </div>
</div>
<div class="cx-row" data-tip={$_("tip.pad_confirm")}>
  <div>
    <div class="rt">{$_("console.pad_confirm")}</div>
    <div class="rd">{$_("console.pad_confirm_desc")}</div>
  </div>
  <div class="rc">
    <span class="cx-padnow"><Glyph btn="a" pad /><Glyph btn="b" pad /></span>
    <Stepper
      value={$padConfirm}
      options={[...CONFIRM_CHOICES]}
      label={confirmLabel}
      onchange={(v) => padConfirm.set(v)}
    />
  </div>
</div>
<div class="cx-row">
  <div>
    <div class="rt">{$_("console.pad_keys")}</div>
    <div class="rd">{$_("console.pad_keys_desc")}</div>
  </div>
</div>
