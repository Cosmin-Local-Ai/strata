<script lang="ts">
  // One split-flap digit, like a station board: the top half of the old digit folds down, then the
  // bottom half of the new one lands. The moving parts only exist while it turns and a timer removes them,
  // so whatever happens to the animation (a paused or hidden dock), the clock is never left wrong or blank.
  import { untrack } from 'svelte'
  let { d }: { d: string } = $props()
  let old = $state<string | null>(null), shown = untrack(() => d)
  let timer: ReturnType<typeof setTimeout> | undefined
  $effect.pre(() => {
    if (d === shown) return
    old = shown
    shown = d
    clearTimeout(timer)
    timer = setTimeout(() => (old = null), 700)
  })
  $effect(() => () => clearTimeout(timer))
</script>

<span class="digit">
  {#if old === null}
    <span class="half top"><b>{d}</b></span>
    <span class="half bottom"><b>{d}</b></span>
  {:else}
    {#key d}
      <span class="half top uncover"><b>{d}</b></span>
      <span class="half bottom cover"><b>{old}</b></span>
      <span class="half top fold"><b>{old}</b></span>
      <span class="half bottom land"><b>{d}</b></span>
    {/key}
  {/if}
</span>

<style>
  .digit { position: relative; display: block; width: calc(var(--h) * 0.58); height: var(--c); perspective: calc(var(--h) * 6); --c: calc(var(--h) * 0.84); --r: calc(var(--h) * 0.14);
           color: var(--fg); font: 650 calc(var(--h) * 0.56)/1 var(--font-display); font-variant-numeric: tabular-nums; }
  /* See-through cards: the dock's glass shows through them. */
  .half { position: absolute; left: 0; right: 0; height: calc(50% - 0.5px); overflow: hidden; background: var(--tile-bg-active, rgba(255, 255, 255, 0.16)); }
  .top { top: 0; border-radius: var(--r) var(--r) 0 0; }
  .bottom { bottom: 0; border-radius: 0 0 var(--r) var(--r); }
  .half b { position: absolute; left: 0; right: 0; height: var(--c); line-height: var(--c); text-align: center; font-weight: inherit; }
  .top b { top: 0; }
  .bottom b { bottom: 0; }
  /* A see-through flap can't hide what's behind it, so the half behind is cut to exactly the part the
     flap doesn't cover at that moment (the cosine of its angle). Linear, with the pace in the steps. */
  .fold { transform-origin: 50% 100%; backface-visibility: hidden; animation: fold 300ms linear both; }
  .uncover { animation: uncover 300ms linear both; }
  .land { transform-origin: 50% 0; backface-visibility: hidden; animation: land 340ms 300ms linear both; }
  .cover { animation: cover 340ms 300ms linear both; }
  @keyframes fold { 0% { transform: rotateX(-0.0deg); } 10% { transform: rotateX(-0.9deg); } 20% { transform: rotateX(-3.6deg); } 30% { transform: rotateX(-8.1deg); } 40% { transform: rotateX(-14.4deg); } 50% { transform: rotateX(-22.5deg); } 60% { transform: rotateX(-32.4deg); } 70% { transform: rotateX(-44.1deg); } 80% { transform: rotateX(-57.6deg); } 90% { transform: rotateX(-72.9deg); } 100% { transform: rotateX(-90.0deg); } }
  @keyframes uncover { 0% { clip-path: inset(0 0 100.0% 0); } 10% { clip-path: inset(0 0 100.0% 0); } 20% { clip-path: inset(0 0 99.8% 0); } 30% { clip-path: inset(0 0 99.0% 0); } 40% { clip-path: inset(0 0 96.9% 0); } 50% { clip-path: inset(0 0 92.4% 0); } 60% { clip-path: inset(0 0 84.4% 0); } 70% { clip-path: inset(0 0 71.8% 0); } 80% { clip-path: inset(0 0 53.6% 0); } 90% { clip-path: inset(0 0 29.4% 0); } 100% { clip-path: inset(0 0 0.0% 0); } }
  @keyframes land { 0% { transform: rotateX(90.0deg); } 10% { transform: rotateX(72.9deg); } 20% { transform: rotateX(57.6deg); } 30% { transform: rotateX(44.1deg); } 40% { transform: rotateX(32.4deg); } 50% { transform: rotateX(22.5deg); } 60% { transform: rotateX(14.4deg); } 70% { transform: rotateX(8.1deg); } 80% { transform: rotateX(3.6deg); } 90% { transform: rotateX(0.9deg); } 100% { transform: rotateX(0.0deg); } }
  @keyframes cover { 0% { clip-path: inset(0.0% 0 0 0); } 10% { clip-path: inset(29.4% 0 0 0); } 20% { clip-path: inset(53.6% 0 0 0); } 30% { clip-path: inset(71.8% 0 0 0); } 40% { clip-path: inset(84.4% 0 0 0); } 50% { clip-path: inset(92.4% 0 0 0); } 60% { clip-path: inset(96.9% 0 0 0); } 70% { clip-path: inset(99.0% 0 0 0); } 80% { clip-path: inset(99.8% 0 0 0); } 90% { clip-path: inset(100.0% 0 0 0); } 100% { clip-path: inset(100.0% 0 0 0); } }
</style>
