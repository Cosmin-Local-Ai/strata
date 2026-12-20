<script lang="ts">
  // Search for a GIF and click it: it's saved on this PC and plays on the tile. Also: paste a link, use a
  // file, or go back to a recent one.
  import { ExternalLink, FolderOpen, KeyRound, LoaderCircle, Search, X } from '@lucide/svelte'
  import { invoke } from '@tauri-apps/api/core'
  import { ipc } from '../../lib/ipc'
  import type { CardProps } from '../types'
  let { item, act }: CardProps = $props()
  type Found = { title: string; preview: string; url: string }
  type Results = { source: string; items: Found[]; next: number | null }

  let q = $state(''), res = $state<Results | null>(null), err = $state(''), busy = $state(false), saving = $state('')
  let recent = $state<string[]>([]), input = $state<HTMLInputElement>()
  let hasKey = $state(false), keyOpen = $state(false), key = $state('')
  const isLink = $derived(/^https?:\/\/\S+$/i.test(q.trim()))
  const current = $derived<string | undefined>(item.options.file)
  const thumb = (p: string, raw = false) => `http://thumb.localhost/${encodeURIComponent(p)}?${raw ? 'raw=1' : 'w=200'}`
  $effect(() => { input?.focus() })
  const loadRecent = () => invoke<string[]>('gif_recent').then((r) => (recent = r))
  loadRecent()
  const loadKey = () => invoke<boolean>('secret_has', { name: 'giphy' }).then((v) => (hasKey = v)).catch(() => {})

  let run = 0
  async function search(more = false) {
    const me = ++run
    busy = true; err = ''
    try {
      const r = await invoke<Results>('gif_search', { query: q.trim(), offset: more ? res?.next ?? 0 : 0 })
      if (me !== run) return
      res = more && res ? { ...r, items: [...res.items, ...r.items.filter((x) => !res!.items.some((y) => y.url === x.url))] } : r
    } catch (e) { if (me === run) { err = String(e); if (!more) res = null } } finally { if (me === run) busy = false }
  }
  // Trending (GIPHY) while the box is empty; without a key there is no trending list.
  loadKey().then(() => { if (hasKey) search() })
  let timer: ReturnType<typeof setTimeout> | undefined
  function typed() {
    clearTimeout(timer)
    if (isLink) return
    if (!q.trim()) { if (hasKey) search(); else { run++; res = null; busy = false }; return }
    timer = setTimeout(() => search(), 350)
  }
  async function use(save: () => Promise<string>, id: string) {
    saving = id; err = ''
    try { act('set-options', { file: await save() }); loadRecent() } catch (e) { err = String(e) } finally { saving = '' }
  }
  const pick = (f: Found) => use(() => invoke<string>('gif_save', { url: f.url }), f.url)
  async function fromFile() {
    const p = await invoke<string | null>('pick_file', { save: false, title: 'Choose a GIF or picture', filters: [['GIFs and pictures', '*.gif;*.webp;*.png;*.jpg;*.jpeg']], defaultName: null })
    if (p) use(() => invoke<string>('gif_import', { path: p }), 'file')
  }
  async function saveKey() {
    if (!key.trim()) return
    await invoke('secret_set', { name: 'giphy', value: key.trim() })
    key = ''; hasKey = true; keyOpen = false; search()
  }
  async function dropKey() { await invoke('secret_delete', { name: 'giphy' }); hasKey = false; keyOpen = false; res = null; if (q.trim()) search() }
</script>

<div class="gc">
  <form class="bar" onsubmit={(e) => { e.preventDefault(); clearTimeout(timer); if (isLink) use(() => invoke<string>('gif_save', { url: q.trim() }), 'link'); else search() }}>
    <Search size={16} /><input bind:this={input} bind:value={q} oninput={typed} placeholder="Search GIFs, or paste a link" spellcheck="false" autocomplete="off" />
    {#if busy || saving}<span class="spin"><LoaderCircle size={15} /></span>{/if}
    {#if isLink}<button class="btn primary" disabled={!!saving}>Use link</button>{/if}
  </form>
  {#if err}<p class="err">{err}</p>{/if}

  {#if res?.items.length}
    <div class="scroll">
      <div class="grid">
        {#each res.items as f (f.url)}
          <button class="g" class:busy={saving === f.url} title={f.title} onclick={() => pick(f)}><img src={f.preview} alt={f.title} loading="lazy" draggable="false" referrerpolicy="no-referrer" /></button>
        {/each}
      </div>
      {#if res.next !== null}<button class="btn more" disabled={busy} onclick={() => search(true)}>More</button>{/if}
    </div>
  {:else if res && !busy}<p class="hint">Nothing found for “{q.trim()}”. Try another word{hasKey ? '' : ', or add a GIPHY key for far more GIFs'}.</p>
  {:else if !q.trim() && !res && !recent.length}<p class="hint">Type what you're looking for, then click a GIF to put it on your dock.</p>{/if}

  {#if recent.length && (!q.trim() || isLink)}
    <h4>Recent</h4>
    <div class="recent">{#each recent.slice(0, 10) as p (p)}<button class="g" class:on={p === current} onclick={() => { act('set-options', { file: p }) }}><img src={thumb(p)} alt="" draggable="false" /></button>{/each}</div>
  {/if}

  <div class="ft">
    <button class="btn" onclick={fromFile}><FolderOpen size={13} /> From this PC</button>
    {#if current}<button class="btn" onclick={() => act('set-options', { file: null })}><X size={13} /> Remove</button>{/if}
    <span class="sp"></span>
    <button class="btn" class:on={keyOpen} onclick={() => (keyOpen = !keyOpen)}><KeyRound size={13} /> {hasKey ? 'GIPHY' : 'Add GIPHY'}</button>
  </div>
  {#if res}<p class="src">{res.source === 'GIPHY' ? 'Powered by GIPHY' : 'From Wikimedia Commons (free, no account)'}</p>{/if}
  {#if keyOpen}
    <div class="key">
      {#if hasKey}<p>Searching GIPHY with your key.</p><button class="btn" onclick={dropKey}>Remove the key</button>
      {:else}
        <p>GIPHY has the GIFs people actually use. A key is free: sign in, choose Create an App, then API, and paste the key here.</p>
        <button class="link" onclick={() => ipc.launch('https://developers.giphy.com/dashboard/')}><ExternalLink size={12} /> Open GIPHY's developer page</button>
        <form onsubmit={(e) => { e.preventDefault(); saveKey() }}><input type="password" bind:value={key} placeholder="GIPHY API key" autocomplete="off" /><button class="btn primary">Save</button></form>
      {/if}
    </div>
  {/if}
</div>

<style>
  .gc { width: 440px; padding: 14px; display: flex; flex-direction: column; gap: 10px; }
  .bar { display: flex; align-items: center; gap: 9px; height: 42px; padding: 0 6px 0 13px; border-radius: 13px; background: var(--surface); color: var(--fg-3); border: 1px solid var(--border); }
  .bar:focus-within { border-color: var(--accent); }
  .bar input { flex: 1; min-width: 0; background: none; border: 0; outline: none; color: var(--fg); font-size: 14px; }
  .scroll { max-height: 380px; overflow-y: auto; border-radius: 12px; display: flex; flex-direction: column; gap: 8px; }
  .grid { columns: 3; column-gap: 6px; }
  .g { display: block; width: 100%; margin: 0 0 6px; border-radius: 10px; overflow: hidden; background: var(--surface); min-height: 50px; break-inside: avoid; transition: filter var(--t-fast); }
  .g img { display: block; width: 100%; }
  .g:hover { filter: brightness(1.18); }
  .g.busy { opacity: 0.45; }
  .recent { display: grid; grid-template-columns: repeat(5, 1fr); gap: 6px; }
  .recent .g { height: 60px; margin: 0; }
  .recent .g img { height: 100%; object-fit: cover; }
  .g.on { box-shadow: 0 0 0 2px var(--accent); }
  h4 { margin: 0; font-size: 12px; font-weight: 600; color: var(--fg-2); }
  .ft { display: flex; gap: 6px; }
  .sp { flex: 1; }
  .btn { display: inline-flex; align-items: center; gap: 6px; padding: 7px 12px; border-radius: 9px; background: var(--surface); font-size: 12.5px; white-space: nowrap; transition: background var(--t-fast), filter var(--t-fast); }
  .btn:hover:not(:disabled), .btn.on { background: var(--surface-hover); }
  .btn:disabled { opacity: 0.5; }
  .btn.primary { background: var(--accent); color: #fff; }
  .btn.primary:hover:not(:disabled) { filter: brightness(1.12); }
  .more { align-self: center; }
  .key { display: flex; flex-direction: column; align-items: flex-start; gap: 9px; padding: 12px; border-radius: 12px; background: var(--surface); }
  .key p { margin: 0; font-size: 12.5px; line-height: 1.45; color: var(--fg-2); }
  .key form { display: flex; gap: 6px; width: 100%; }
  .key input { flex: 1; padding: 7px 10px; border-radius: 9px; border: 1px solid var(--border); background: var(--surface); outline: none; color: var(--fg); }
  .key input:focus { border-color: var(--accent); }
  .link { display: inline-flex; align-items: center; gap: 6px; color: var(--accent); font-size: 12.5px; }
  .hint, .src { margin: 0; font-size: 12px; color: var(--fg-3); line-height: 1.45; }
  .err { margin: 0; font-size: 12.5px; color: var(--danger); }
  .spin { display: grid; animation: r 0.9s linear infinite; color: var(--accent); margin-right: 6px; }
  @keyframes r { to { transform: rotate(360deg); } }
</style>
