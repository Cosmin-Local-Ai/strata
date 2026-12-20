<script lang="ts">
  import { Smartphone } from '@lucide/svelte'
  import type { TileProps } from '../types'
  import { phone, usePhone } from './phone.svelte'
  let { active }: TileProps = $props()
  usePhone()
  // New since the card was last open.
  let seen = $state(0)
  $effect(() => { if (active) seen = phone.value.received[0]?.at ?? 0 })
  const fresh = $derived(phone.value.received.filter((r) => r.at > seen).length)
</script>

<span class="wrap"><Smartphone size="50%" strokeWidth={1.8} />{#if fresh && !active}<span class="badge">{fresh}</span>{:else if phone.value.on}<i class="dot"></i>{/if}</span>

<style>
  .wrap { position: relative; display: grid; place-items: center; width: 100%; height: 100%; }
  .badge { position: absolute; top: 8%; right: 8%; min-width: 16px; height: 16px; padding: 0 4px; border-radius: 8px; background: var(--accent); color: white; font: 600 10px/16px var(--font); text-align: center; }
  .dot { position: absolute; bottom: 14%; right: 18%; width: 8px; height: 8px; border-radius: 4px; background: var(--good); }
</style>
