<script lang="ts">
  // Download (filled) and upload (line) over the last two minutes, as smooth curves that fill whatever
  // box they're given. Newest at the right; the time axis is fixed, so the curve grows in from the right
  // instead of stretching. Below 100 KB/s the scale stays put: background chatter isn't a mountain range.
  import { curve } from '../../lib/ui/curve'
  let { down, up, points = 60, line = 2 }: { down: number[]; up: number[]; points?: number; line?: number } = $props()
  const uid = `nc${Math.random().toString(36).slice(2, 8)}`
  const W = 300, H = 100
  const top = $derived(Math.max(100 * 1024, ...down.slice(-points), ...up.slice(-points)))
  const pts = (v: number[]) => { const l = v.slice(-points); return l.map((x, i) => [W - ((l.length - 1 - i) / (points - 1)) * W, H - 3 - (x / top) * (H - 10)] as const) }
  const d = $derived(pts(down)), u = $derived(pts(up))
  const dl = $derived(curve(d)), ul = $derived(curve(u))
</script>

<svg viewBox="0 0 {W} {H}" preserveAspectRatio="none" aria-hidden="true" style="--w:{line}px">
  <defs><linearGradient id={uid} x1="0" y1="0" x2="0" y2="1"><stop offset="0" stop-color="var(--accent)" stop-opacity="0.5" /><stop offset="1" stop-color="var(--accent)" stop-opacity="0.04" /></linearGradient></defs>
  {#if d.length > 1}
    <path d="{dl} L{W},{H} L{d[0][0]},{H} Z" fill="url(#{uid})" />
    <path class="l" d={dl} /><path class="l up" d={ul} />
  {/if}
</svg>

<style>
  svg { display: block; width: 100%; height: 100%; }
  .l { fill: none; stroke: var(--accent); stroke-width: var(--w); stroke-linecap: round; stroke-linejoin: round; vector-effect: non-scaling-stroke; }
  .up { stroke: #64d2ff; }
</style>
