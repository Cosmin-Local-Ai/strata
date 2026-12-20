<script lang="ts">
  // CPU ring · RAM ring · Top CPU · Top RAM · Network · Storage (one component, chosen by widget id).
  import { ArrowDown, ArrowUp, HardDrive } from '@lucide/svelte'
  import type { TileProps } from '../types'
  import Ring from './Ring.svelte'
  import NetChart from './NetChart.svelte'
  import { gb, rate, stats, useStats } from './stats.svelte'
  let { item }: TileProps = $props()
  const id = $derived(item.widget)
  $effect(() => useStats({ procs: id === 'top-cpu' || id === 'top-ram', drives: id === 'storage' || id === 'drives' }))
  const s = $derived(stats.value)
  const ram = $derived(s ? s.ramUsed / Math.max(1, s.ramTotal) : 0)
  const sys = $derived(s?.drives.find((d) => d.mount === item.options.drive) ?? s?.drives.find((d) => d.mount.toUpperCase().startsWith('C')) ?? s?.drives[0])
</script>

{#if id === 'cpu'}
  <span class="col"><Ring value={(s?.cpu ?? 0) / 100} size={30} label={`${Math.round(s?.cpu ?? 0)}`} /><small>CPU</small></span>
{:else if id === 'ram'}
  <span class="col"><Ring value={ram} size={30} label={`${Math.round(ram * 100)}`}  /><small>RAM</small></span>
{:else if id === 'top-cpu' || id === 'top-ram'}
  {@const p = (id === 'top-cpu' ? s?.topCpu : s?.topRam)?.[0]}
  <span class="top">
    <small>{id === 'top-cpu' ? 'Top CPU' : 'Top RAM'}</small>
    <strong>{p?.name ?? '…'}</strong>
    <span class="v">{p ? (id === 'top-cpu' ? `${p.value.toFixed(1)}%` : gb(p.value)) : ''}</span>
  </span>
{:else if id === 'network'}
  <span class="net">
    <span class="plot"><NetChart down={stats.down} up={stats.up} points={30} /></span>
    <span class="rates"><span><ArrowDown size={11} />{rate(s?.netDown ?? 0)}</span><span class="muted"><ArrowUp size={11} />{rate(s?.netUp ?? 0)}</span></span>
  </span>
{:else if id === 'drives'}
  <span class="col">
    {#each s?.drives ?? [] as d (d.mount)}<span class="dr" title="{d.mount} {gb(d.free)} free of {gb(d.total)}"><Ring value={1 - d.free / Math.max(1, d.total)} size={26} color={1 - d.free / Math.max(1, d.total) > 0.9 ? 'var(--danger)' : 'var(--accent)'} label={d.mount.slice(0, 1)} /></span>{:else}<HardDrive size={18} />{/each}
  </span>
{:else if id === 'storage'}
  <span class="col">
    {#if sys}<Ring value={1 - sys.free / Math.max(1, sys.total)} size={30}  label={sys.mount.slice(0, 1)} />{:else}<HardDrive size={18} />{/if}
    <small>{sys ? `${gb(sys.free)} free` : 'Storage'}</small>
  </span>
{/if}

<style>
  .col { display: flex; align-items: center; gap: 7px; padding: 0 10px; height: 100%; }
  .col small { min-width: 30px; font-variant-numeric: tabular-nums; }
  small { font-size: 11px; color: var(--fg-2); white-space: nowrap; }
  .top { display: flex; flex-direction: column; justify-content: center; padding: 0 12px; height: 100%; line-height: 1.15; width: 104px; } /* fixed: name changes never move neighbours */
  .top strong { font-size: 12.5px; white-space: nowrap; overflow: hidden; text-overflow: ellipsis; }
  .v { font-size: 11px; color: var(--fg-2); font-variant-numeric: tabular-nums; }
  .net { display: flex; align-items: center; gap: 9px; padding: 0 10px 0 4px; height: 100%; }
  /* The chart takes the tile's full height, in a rounded panel of its own. */
  .plot { width: calc(var(--tile, 44px) * 2.5); height: calc(100% - 8px); border-radius: calc(var(--tile-r, 10px) - 3px); overflow: hidden; background: var(--surface); }
  .rates { display: flex; flex-direction: column; width: 70px; /* fixed: changing speeds never move neighbours */ font-size: 11.5px; font-weight: 600; font-variant-numeric: tabular-nums; line-height: 1.25; }
  .rates span { display: flex; align-items: center; gap: 3px; white-space: nowrap; }
  .muted { color: var(--fg-2); }
</style>
