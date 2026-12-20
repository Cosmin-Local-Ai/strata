<script lang="ts">
  // Scan the code with the phone's camera: files and text go both ways over your own network
  // (src-tauri/src/phone.rs). Sharing starts with the card and stops after 10 minutes without use.
  import { Check, Copy, FileText, FolderOpen, Plus, Smartphone, X } from '@lucide/svelte'
  import { invoke } from '@tauri-apps/api/core'
  import { iconUrl, ipc } from '../../lib/ipc'
  import type { CardProps } from '../types'
  import { phone, size, usePhone, type PhoneState } from './phone.svelte'
  let { close }: CardProps = $props()
  usePhone()
  const s = $derived(phone.value)
  let err = $state(''), help = $state(false), copied = $state('')
  async function start() { err = ''; try { phone.value = await invoke<PhoneState>('phone_start') } catch (e) { err = String(e) } }
  start()
  async function add() {
    const p = await invoke<string[]>('pick_files', { title: 'Choose files for your phone' })
    if (p.length) phone.value = await invoke<PhoneState>('phone_share', { paths: p })
  }
  async function copy(t: string, id: string) { await navigator.clipboard.writeText(t); copied = id; setTimeout(() => (copied = ''), 1200) }
  const isPic = (p: string) => /\.(jpe?g|png|gif|webp|bmp)$/i.test(p)
</script>

<div class="ph">
  <div class="hd"><Smartphone size={17} /><strong>Phone</strong><span class="sp"></span>
    {#if s.on}<button class="btn" onclick={() => invoke('phone_stop')}>Stop sharing</button>{/if}
  </div>
  {#if s.on && s.url}
    <div class="scan">
      <div class="qr">{@html s.qr}</div>
      <div class="how">
        <strong>{s.seen ? 'Phone connected' : 'Scan with your phone'}</strong>
        <p>{s.seen ? 'Choose photos or files on the phone and they arrive here.' : 'Open the camera and point it at the code. The phone must be on the same network as this PC.'}</p>
        <button class="btn" onclick={() => copy(s.url, 'url')}>{#if copied === 'url'}<Check size={13} /> Copied{:else}<Copy size={13} /> Copy address{/if}</button>
        {#if !s.seen}<button class="link" onclick={() => (help = !help)}>The page doesn't open?</button>{/if}
      </div>
    </div>
    {#if help && !s.seen}
      <div class="help"><p>Windows Firewall is probably holding the phone back. If Windows asked whether Strata may use your network, choose Allow. If you already closed that question: open the list, find Strata, and tick both Private and Public.</p>
        <button class="btn" onclick={() => ipc.launch('control.exe', '/name Microsoft.WindowsFirewall /page pageConfigureApps')}>Open the firewall list</button></div>
    {/if}
  {:else}
    <div class="off"><p>{err || 'Sharing is off.'}</p><button class="btn primary" onclick={start}>Start sharing</button></div>
  {/if}

  <div class="row"><h4>For your phone</h4><button class="btn" onclick={add}><Plus size={13} /> Add files</button></div>
  {#if s.files.length}
    <ul>{#each s.files as f (f.id)}<li><span class="nm">{f.name}</span><small>{size(f.size)}</small><button class="ic" aria-label="Take back" title="Stop offering this file" onclick={() => invoke('phone_unshare', { id: f.id })}><X size={13} /></button></li>{/each}</ul>
  {:else}<p class="hint">Add files here, or drop them on the Phone tile. They show up on the phone's page.</p>{/if}

  <div class="row"><h4>From your phone</h4><button class="btn" onclick={async () => { ipc.launch(await invoke<string>('phone_inbox')); close() }}><FolderOpen size={13} /> Open folder</button></div>
  {#if s.received.length}
    <ul class="got">
      {#each s.received as r (r.at + r.name)}
        {#if r.text !== null}
          <li><span class="pic"><FileText size={16} /></span><span class="nm">{r.text}</span><button class="ic" aria-label="Copy" title="Copy" onclick={() => copy(r.text!, String(r.at))}>{#if copied === String(r.at)}<Check size={13} />{:else}<Copy size={13} />{/if}</button></li>
        {:else}
          <li><button class="open" onclick={() => { ipc.launch(r.path); close() }}><span class="pic"><img src={isPic(r.path) ? `http://thumb.localhost/${encodeURIComponent(r.path)}?w=96` : iconUrl(r.path, 32)} class:cover={isPic(r.path)} alt="" /></span><span class="nm">{r.name}</span><small>{size(r.size)}</small></button></li>
        {/if}
      {/each}
    </ul>
    <button class="link" onclick={() => invoke('phone_forget')}>Clear this list (the files stay)</button>
  {:else}<p class="hint">Files land in Downloads, in the folder “From phone”. Text goes to the clipboard.</p>{/if}
</div>

<style>
  .ph { width: 400px; max-height: 640px; overflow-y: auto; padding: 14px; display: flex; flex-direction: column; gap: 11px; }
  .hd, .row { display: flex; align-items: center; gap: 8px; }
  .hd strong { font: 600 15px var(--font-display); }
  .sp { flex: 1; }
  .row { justify-content: space-between; }
  h4 { margin: 0; font-size: 13px; font-weight: 600; }
  .scan { display: flex; gap: 14px; align-items: center; }
  .qr { width: 156px; height: 156px; flex: none; border-radius: 16px; background: #fff; overflow: hidden; padding: 2px; }
  .qr :global(svg) { width: 100%; height: 100%; display: block; }
  .how { display: flex; flex-direction: column; align-items: flex-start; gap: 8px; }
  .how strong { font-size: 14.5px; }
  p { margin: 0; font-size: 12.5px; line-height: 1.45; color: var(--fg-2); }
  .hint { color: var(--fg-3); }
  .help, .off { display: flex; flex-direction: column; align-items: flex-start; gap: 9px; padding: 12px; border-radius: 12px; background: var(--surface); }
  .btn { display: inline-flex; align-items: center; gap: 6px; padding: 6px 12px; border-radius: 9px; background: var(--surface-hover); font-size: 12.5px; white-space: nowrap; transition: background var(--t-fast), filter var(--t-fast); }
  .btn:hover { background: var(--surface-press); }
  .btn.primary { background: var(--accent); color: #fff; }
  .btn.primary:hover { filter: brightness(1.12); }
  .link { font-size: 12px; color: var(--fg-3); align-self: flex-start; }
  .link:hover { color: var(--fg); }
  ul { list-style: none; margin: 0; padding: 0; display: flex; flex-direction: column; gap: 3px; }
  li { display: flex; align-items: center; gap: 9px; border-radius: 10px; background: var(--surface); padding: 7px 8px 7px 11px; min-height: 40px; }
  li:has(.open) { padding: 0; }
  .open { flex: 1; min-width: 0; display: flex; align-items: center; gap: 10px; padding: 6px 11px 6px 7px; border-radius: 10px; text-align: left; }
  .open:hover { background: var(--surface-hover); }
  .nm { flex: 1; min-width: 0; font-size: 13px; white-space: nowrap; overflow: hidden; text-overflow: ellipsis; }
  small { font-size: 11.5px; color: var(--fg-3); flex: none; }
  .pic { width: 34px; height: 34px; border-radius: 8px; display: grid; place-items: center; overflow: hidden; flex: none; color: var(--fg-2); }
  .got li:not(:has(.open)) { padding-left: 7px; }
  .pic img { width: 24px; height: 24px; object-fit: contain; }
  .pic img.cover { width: 100%; height: 100%; object-fit: cover; }
  .ic { width: 26px; height: 26px; border-radius: 8px; display: grid; place-items: center; color: var(--fg-3); flex: none; }
  .ic:hover { background: var(--surface-press); color: var(--fg); }
</style>
