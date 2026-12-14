<script lang="ts">
  /**
   * A background in its box, the whole window or the shop's small copy of a
   * game's page: Steam's wide art fills it, anything else is cut at most
   * `MOST_CUT` a side over a blurred copy of itself (`stageShape.ts`). Drawn
   * right at once when its shape was read before it was shown, as the stage
   * does; filling the box until then otherwise.
   */
  import { MOST_CUT, shapeNow, stageShape, type StageShape } from "./stageShape";

  let { url }: { url: string } = $props();

  let late = $state<{ url: string; shape: StageShape } | null>(null);
  const shape = $derived(shapeNow(url) ?? (late?.url === url ? late.shape : null));
  $effect(() => {
    const u = url;
    if (shapeNow(u)) return;
    let alive = true;
    void stageShape(u).then((s) => {
      if (alive) late = { url: u, shape: s };
    });
    return () => {
      alive = false;
    };
  });
  const fill = $derived(shape?.fill ?? null);
</script>

<div class="pic" style:--cut={MOST_CUT}>
  {#if fill}
    <img class="fill" src={fill} alt="" draggable="false" />
  {/if}
  <img class:fit={fill != null} src={url} alt="" draggable="false" style:--ar={fill ? shape?.ar : null} />
</div>

<style>
  .pic {
    position: absolute;
    inset: 0;
    overflow: hidden;
    container-type: size;
  }
  img {
    position: absolute;
    inset: 0;
    width: 100%;
    height: 100%;
    object-fit: cover;
    object-position: 50% var(--stage-y, 30%);
  }
  .fill {
    object-position: 50% 50%;
  }
  /* As wide as filling the box makes it, but no wider than losing `--cut`
     off each side (or off the top and bottom, for a tall one). Up 30 % of
     what is cut off the height, as `--stage-y` has it when the box is filled;
     in the middle when it is shorter than the box. */
  img.fit {
    --w: min(
      max(100cqw, 100cqh * var(--ar)),
      100cqw / (1 - 2 * var(--cut)),
      100cqh * var(--ar) / (1 - 2 * var(--cut))
    );
    --room: calc(100cqh - var(--w) / var(--ar));
    inset: auto;
    max-width: none;
    left: calc((100cqw - var(--w)) / 2);
    top: calc(min(0px, var(--room)) * 0.3 + max(0px, var(--room)) * 0.5);
    width: var(--w);
    height: calc(var(--w) / var(--ar));
  }
</style>
