<script lang="ts">
  // The GIF you picked, as wide as its shape asks for. While a game or local AI has the PC (yield mode)
  // a still frame stands in, and "Play only when pointed at" does the same by choice.
  import { ImagePlay } from '@lucide/svelte'
  import { listen } from '@tauri-apps/api/event'
  import type { TileProps } from '../types'
  let { item }: TileProps = $props()
  const file = $derived<string | undefined>(item.options.file)
  let still = $state(false), over = $state(false), broken = $state(false)
  $effect(() => { const un = listen<{ active: boolean }>('dock:yield', (e) => (still = e.payload.active)); return () => { un.then((f) => f()) } })
  $effect(() => { void file; broken = false })
  const play = $derived(!still && (!item.options.hoverOnly || over))
  const src = $derived(file ? `http://thumb.localhost/${encodeURIComponent(file)}?${play ? 'raw=1' : 'w=320'}` : '')
</script>

<!-- svelte-ignore a11y_no_static_element_interactions -->
<span class="gif" class:empty={!file || broken} onmouseenter={() => (over = true)} onmouseleave={() => (over = false)}>
  {#if file && !broken}<img {src} alt="GIF" draggable="false" onerror={() => (broken = true)} />{:else}<ImagePlay size="48%" strokeWidth={1.8} />{/if}
</span>

<style>
  .gif { display: grid; place-items: center; height: var(--tile, 44px); min-width: var(--tile, 44px); border-radius: var(--tile-r, 10px); overflow: hidden; }
  .gif.empty { width: var(--tile, 44px); }
  img { display: block; height: 100%; width: auto; min-width: 100%; max-width: calc(var(--tile, 44px) * 2.6); object-fit: cover; }
</style>
