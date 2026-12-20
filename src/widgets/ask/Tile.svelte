<script lang="ts">
  import { Search, Sparkles } from '@lucide/svelte'
  import type { TileProps } from '../types'
  let { item }: TileProps = $props()
</script>

{#if item.options.small}<span class="one"><Sparkles size="46%" strokeWidth={1.9} /></span>
{:else}<span class="ask"><Search size={15} /><span>Search or ask</span><Sparkles size={14} /></span>{/if}

<style>
  .ask { display: flex; align-items: center; gap: 9px; width: calc(var(--tile, 44px) * 3.9); min-width: 150px; height: 100%; padding: 0 12px; color: var(--fg-2); font-size: 13px; }
  .ask span { flex: 1; white-space: nowrap; overflow: hidden; text-overflow: ellipsis; }
  .ask :global(svg) { flex: none; }
  .one { display: grid; place-items: center; width: var(--tile, 44px); height: 100%; }
</style>
