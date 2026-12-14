<script lang="ts">
  // The placeholder the router shows while a route's chunk loads.
  //
  // It is deliberately invisible at first: navigating to an already-cached chunk
  // resolves in a microtask, and without the delay the spinner would flash on
  // *every* page change. With it, it only appears when the load takes long enough
  // that showing nothing would feel odd.
</script>

<!-- The same wait as the app's first moment (`App.svelte`) and the update
     screen's: the name and a bar that moves. -->
<div class="route-fallback cx-boot" role="status" aria-label="Hoard">
  <div class="in"><b>Hoard</b><span class="bar"><i></i></span></div>
</div>

<style>
  .route-fallback {
    opacity: 0;
    animation: route-fallback-in 120ms ease-out 200ms forwards;
  }

  @keyframes route-fallback-in {
    to {
      opacity: 1;
    }
  }

  /* Honours anybody asking for less motion: no fade, but the delay is kept so fast
     navigations still do not flash. */
  @media (prefers-reduced-motion: reduce) {
    .route-fallback {
      animation: route-fallback-in 0ms linear 200ms forwards;
    }
  }
</style>
