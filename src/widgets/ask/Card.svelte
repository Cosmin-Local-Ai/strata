<script lang="ts">
  // Ask: one box for everything. What you type is matched on this PC first (sums, units, money, time,
  // weather, commands, apps, files, widgets); the AI row hands it to the AI running on this PC, if any
  // (src-tauri/src/ai.rs). Nothing goes to the AI until you choose that row.
  import { Calculator, Check, CircleStop, CloudSun, Copy, Folder, Globe, LayoutGrid, Search, Settings2, Sparkles, TriangleAlert, Zap } from '@lucide/svelte'
  import { invoke } from '@tauri-apps/api/core'
  import { listen } from '@tauri-apps/api/event'
  import { findFiles, score, type FileHit } from '../../lib/find'
  import { iconUrl, ipc } from '../../lib/ipc'
  import { settings } from '../../lib/stores.svelte'
  import { SETTINGS } from '../startsearch/settings'
  import { DEFAULT_PLACE, describe, fetchWeather, searchPlaces, type Place } from '../weather/weather'
  import { widgets } from '../index'
  import type { CardProps } from '../types'
  import { calls, make, maybeCalls, prompt, typed, type Act } from './actions'
  import { instant, money, moneyText, type Answer } from './answers'
  let { close }: CardProps = $props()

  type App = { name: string; target: string }
  type Server = { name: string; url: string; models: string[]; loading: boolean }
  type Row = { key: string; kind: 'answer' | 'action' | 'app' | 'setting' | 'file' | 'widget' | 'ai' | 'web'; name: string; sub: string; hint: string; icon?: string; pic?: boolean; folder?: boolean; run: (alt?: boolean) => unknown }

  let q = $state(''), sel = $state(0), input = $state<HTMLInputElement>(), list = $state<HTMLElement>(), chat = $state<HTMLElement>()
  let apps = $state<App[]>([]), files = $state<FileHit[]>([])
  let live = $state<{ q: string; a: Answer; weather: boolean } | null>(null)
  let copied = $state(''), err = $state(''), sure = $state<Act | null>(null), did = $state('')
  $effect(() => { input?.focus() })
  invoke<App[]>('start_apps').then((v) => (apps = v))

  // ---- the AI on this PC
  let servers = $state<Server[] | null>(null), setup = $state(false), url = $state(settings.value?.aiUrl ?? '')
  const findAi = () => invoke<Server[]>('ai_servers').then((v) => (servers = v)).catch(() => (servers = []))
  findAi()
  const ai = $derived(servers?.[0])
  // Big models take a while to load: look again until it's ready.
  $effect(() => { if (!ai?.loading) return; const t = setTimeout(findAi, 1500); return () => clearTimeout(t) })
  const model = $derived(ai ? (ai.models.includes(settings.value?.aiModel ?? '') ? settings.value!.aiModel : ai.models[0]) : '')
  async function saveUrl() { await invoke('settings_update', { patch: { aiUrl: url.trim() } }); servers = null; findAi() }

  type Turn = { q: string; a: string; busy: boolean; error?: string; did?: string[] }
  let turns = $state<Turn[]>([]), asking = ''
  const busy = $derived(turns.some((t) => t.busy))
  $effect(() => {
    const un = listen<{ id: string; text: string }>('ai:text', (e) => {
      const t = turns[turns.length - 1]
      if (t?.busy && e.payload.id === asking && !maybeCalls(e.payload.text)) t.a = e.payload.text
    })
    return () => { un.then((f) => f()); invoke('ai_stop') }
  })
  $effect(() => { const t = turns[turns.length - 1]; void t?.a; void t?.did; chat?.scrollTo({ top: chat.scrollHeight }) })

  async function ask() {
    const text = q.trim()
    if (!text || busy) return
    if (!ai) { setup = true; return }
    if (ai.loading) { findAi(); return }
    const history = turns.filter((t) => !t.error && t.a).slice(-3).flatMap((t) => [{ role: 'user', content: t.q }, { role: 'assistant', content: t.a }])
    const names = widgets.filter((w) => !w.hidden && w.id !== 'app').map((w) => w.id).join(', ')
    turns.push({ q: text, a: '', busy: true })
    const t = turns[turns.length - 1]
    asking = 'a' + Date.now(); q = ''; setup = false
    try {
      const reply = await invoke<string>('ai_ask', { id: asking, messages: [{ role: 'system', content: prompt(names) }, ...history, { role: 'user', content: text }] })
      const todo = calls(reply)
      if (!todo) t.a = reply || 'No answer came back.'
      else if (!todo.length) t.error = 'The AI meant to do something, but not in a way Strata understands. Try other words.'
      else {
        const out: string[] = []
        for (const c of todo) {
          const a = fromAi(c.action!, c.value)
          if (!a) out.push(`Can't do “${c.action}”`)
          else if (a.confirm) { sure = a; out.push(`Waiting for your OK: ${a.label}`) }
          else { try { await a.run(); out.push(a.done || a.label) } catch (e) { out.push(`${a.label}: ${e}`) } }
        }
        t.did = out
      }
    } catch (e) {
      if (String(e) === 'stopped') t.a ||= 'Stopped.'
      else if (String(e) === 'no-ai') { t.error = 'The AI is no longer running.'; servers = [] }
      else t.error = String(e)
    } finally { t.busy = false; input?.focus() }
  }
  function fromAi(id: string, v: unknown): Act | null {
    const name = String(v ?? '').trim()
    if (id === 'open_app') { const a = best(name); return a ? { id, label: `Open ${a.name}`, done: `Opened ${a.name}`, run: () => ipc.launch(a.target) } : null }
    if (id === 'web_search') return name ? { id, label: `Search for ${name}`, done: `Searched the web for “${name}”`, run: () => ipc.launch(web(name)) } : null
    if (id === 'add_widget') {
      const w = widgets.find((x) => x.id === name && !x.hidden && x.id !== 'app')
      return w ? { id, label: `Add ${w.name}`, done: onDock(w.id) ? `${w.name} is already on the dock` : `${w.name} is on the dock`, run: async () => addWidget(w.id) } : null
    }
    return settings.value ? make(id, v, settings.value) : null
  }

  // ---- results on this PC
  const web = (t: string) => `https://www.google.com/search?q=${encodeURIComponent(t)}`
  const best = (t: string) => apps.map((a) => ({ a, s: score(t, a.name) })).filter((x) => x.s >= 50).sort((x, y) => y.s - x.s)[0]?.a
  const onDock = (id: string) => !!settings.value?.items.some((i) => i.widget === id)
  function addWidget(id: string) { if (settings.value && !onDock(id)) ipc.setItems([...settings.value.items, { uid: `${id}-${Date.now().toString(36)}`, widget: id, options: {} }]) }
  async function copy(t: string, key: string) { await navigator.clipboard.writeText(t); copied = key; setTimeout(() => (copied = ''), 1200) }
  async function act(a: Act) {
    if (a.confirm && sure?.id !== a.id) { sure = a; return }
    sure = null; err = ''
    // These need the screen or the focus for themselves.
    if (['show_desktop', 'screenshot', 'lock', 'restart_strata'].includes(a.id)) close()
    try { await a.run(); q = ''; did = a.done } catch (e) { err = String(e) }
  }
  async function open(target: string, alt = false) {
    try { if (alt) await invoke('reveal', { target }); else await ipc.launch(target); close() } catch (e) { err = String(e) }
  }
  const PIC = /\.(jpe?g|png|gif|webp|bmp)$/i

  const sum = $derived(instant(q))
  const commands = $derived(settings.value ? typed(q, settings.value) : [])
  const answerRow = (a: Answer, key: string, weather = false): Row => ({ key, kind: 'answer', name: a.text, sub: a.sub, icon: weather ? 'weather' : 'calc', hint: 'Copy', run: () => copy(a.copy, key) })
  const rows = $derived.by((): Row[] => {
    const t = q.trim()
    if (!t || !settings.value) return []
    const out: Row[] = []
    if (sum) out.push(answerRow(sum, 'sum'))
    if (live?.q === t) out.push(answerRow(live.a, 'live', live.weather))
    for (const a of commands) out.push({ key: 'act:' + a.id, kind: 'action', name: a.label, sub: 'On this PC', hint: 'Do it', run: () => act(a) })
    const aiRow: Row = {
      key: 'ai', kind: 'ai', name: ai ? `Ask AI: ${t}` : 'Ask AI', hint: ai ? 'Ask' : 'Set up', run: ask,
      sub: ai?.loading ? `${ai.name} is loading its model…` : ai ? (settings.value?.aiUrl ? ai.name : `${ai.name}, on this PC`) : servers === null ? 'Looking for an AI on this PC…' : 'No AI is running on this PC',
    }
    // A sentence or a question, or a talk already going, is meant for the AI; a word or two is a search.
    const sentence = !!ai && (t.endsWith('?') || t.split(/\s+/).length >= 4 || turns.length > 0)
    if (sentence && !out.length) out.push(aiRow)
    for (const { a } of apps.map((a) => ({ a, n: score(t, a.name) })).filter((x) => x.n > 0).sort((x, y) => y.n - x.n).slice(0, 4))
      out.push({ key: 'app:' + a.target, kind: 'app', name: a.name, sub: 'App', icon: a.target, hint: 'Open', run: () => open(a.target) })
    if (!sentence) {
      for (const { p } of SETTINGS.map((p) => ({ p, n: score(t, p.name, p.words) })).filter((x) => x.n > 0).sort((x, y) => y.n - x.n).slice(0, 2))
        out.push({ key: 'set:' + p.uri, kind: 'setting', name: p.name, sub: 'Windows Settings', hint: 'Open', run: () => { const [exe, ...args] = p.uri.split(' '); ipc.launch(exe, args.length ? args.join(' ') : undefined).then(close).catch((e) => (err = String(e))) } })
      for (const { w } of widgets.filter((w) => !w.hidden && w.id !== 'app').map((w) => ({ w, n: score(t, w.name) })).filter((x) => x.n >= 70).sort((x, y) => y.n - x.n).slice(0, 2)) {
        const on = onDock(w.id)
        out.push({ key: 'w:' + w.id, kind: 'widget', name: w.name, sub: on ? 'Widget, already on your dock' : 'Widget', hint: on ? 'On the dock' : 'Add to dock', run: () => { if (!on) { addWidget(w.id); q = ''; did = `${w.name} is on the dock` } } })
      }
    }
    for (const f of files) out.push({ key: 'f:' + f.path, kind: 'file', name: f.name, sub: f.path.replace(/\\[^\\]*$/, ''), icon: f.path, pic: PIC.test(f.name), folder: f.folder, hint: 'Open', run: (alt) => open(f.path, alt) })
    if (!out.includes(aiRow)) out.push(aiRow)
    out.push({ key: 'web', kind: 'web', name: t, sub: 'Search the web', hint: 'Search', run: () => open(web(t)) })
    return out
  })
  $effect(() => { if (q) { sel = 0; sure = null; did = ''; err = '' } })
  $effect(() => { void sel; list?.querySelector('.sel')?.scrollIntoView({ block: 'nearest' }) })

  // Results that need a lookup: files, exchange rates, weather.
  let timer: ReturnType<typeof setTimeout> | undefined
  const rates = new Map<string, Record<string, number>>()
  $effect(() => {
    const t = q.trim()
    clearTimeout(timer)
    if (t.length < 2) { files = []; return }
    timer = setTimeout(async () => {
      findFiles(t, 6).then((f) => { if (q.trim() === t) files = f }).catch(() => (files = []))
      const m = money(t), w = /^(?:the )?weather(?: (?:in|for|at) (.+?))?\??$/i.exec(t)
      try {
        if (m) {
          if (!rates.has(m.from)) rates.set(m.from, (await invoke<{ rates: Record<string, number> }>('http_get', { url: `https://api.frankfurter.dev/v1/latest?base=${m.from}` })).rates)
          const r = rates.get(m.from)?.[m.to]
          if (r && q.trim() === t) live = { q: t, a: moneyText(m.amount, m.from, m.to, r), weather: false }
        } else if (w) {
          const mine = settings.value?.items.map((i) => i.options?.place as Place | undefined).find((p) => p?.lat !== undefined)
          const p = w[1] ? (await searchPlaces(w[1]))[0] : mine ?? DEFAULT_PLACE
          if (!p) return
          const r = await fetchWeather(p), d = r.daily[0], now = `${Math.round(r.current.temp)}°, ${describe(r.current.code).text.toLowerCase()}`
          if (q.trim() === t) live = { q: t, a: { text: now, sub: `${p.name} · high ${Math.round(d.max)}°, low ${Math.round(d.min)}°`, copy: `${p.name}: ${now}` }, weather: true }
        }
      } catch { /* offline: the other rows still work */ }
    }, 140)
  })

  function key(e: KeyboardEvent) {
    if (e.key === 'ArrowDown') { e.preventDefault(); sel = Math.min(rows.length - 1, sel + 1) }
    else if (e.key === 'ArrowUp') { e.preventDefault(); sel = Math.max(0, sel - 1) }
    else if (e.key === 'Enter') { e.preventDefault(); if (sure) act(sure); else rows[sel]?.run(e.ctrlKey) }
    else if (e.key === 'Escape' && sure) { e.preventDefault(); e.stopPropagation(); sure = null }
  }
  const hideIcon = (e: Event) => { (e.currentTarget as HTMLImageElement).style.visibility = 'hidden' }
</script>

<div class="ak">
  <label class="bar"><Search size={17} /><input bind:this={input} bind:value={q} onkeydown={key} placeholder={turns.length ? 'Ask a follow-up, or search' : 'Search, ask, or say what to do'} spellcheck="false" autocomplete="off" />
    {#if busy}<button class="ic" aria-label="Stop" title="Stop" onclick={() => invoke('ai_stop')}><CircleStop size={16} /></button>{/if}
    <button class="ic" class:on={setup} aria-label="AI settings" title="Which AI answers" onclick={() => { setup = !setup; if (setup) findAi() }}><Settings2 size={15} /></button>
  </label>

  {#if setup}
    <div class="box">
      {#if ai}
        <p><b>{ai.name}</b> {ai.loading ? 'is loading its model and will answer here in a moment.' : settings.value?.aiUrl ? 'answers here, at the address below.' : 'is running on this PC and answers here. Your questions stay on this PC.'}</p>
        {#if ai.models.length > 1}<label class="f">Model <select value={model} onchange={(e) => invoke('settings_update', { patch: { aiModel: e.currentTarget.value } })}>{#each ai.models as m (m)}<option>{m}</option>{/each}</select></label>{:else}<p class="dim">{model}</p>{/if}
      {:else if servers === null}<p>Looking for an AI on this PC…</p>
      {:else}<p>Ask uses the AI you run yourself: Basalt, llama.cpp and its forks, LM Studio, Ollama, or anything with an OpenAI-style address. Start it and Strata finds it. Search, sums and commands work without one.</p>{/if}
      <form class="f" onsubmit={(e) => { e.preventDefault(); saveUrl() }}>Address <input bind:value={url} placeholder="Found automatically" title="For example http://localhost:8080" spellcheck="false" /><button class="btn">{ai ? 'Save' : 'Look again'}</button></form>
    </div>
  {/if}

  {#if turns.length}
    <div class="chat" bind:this={chat}>
      {#each turns as t, i}
        <div class="turn"><p class="me">{t.q}</p>
          {#if t.error}<p class="err">{t.error}</p>
          {:else if t.did}{#each t.did as d}<p class="did"><Check size={14} /> {d}</p>{/each}
          {:else if t.a}<p class="a">{t.a}</p>
            {#if !t.busy}<button class="ic cp" title="Copy" aria-label="Copy the answer" onclick={() => copy(t.a, 't' + i)}>{#if copied === 't' + i}<Check size={14} />{:else}<Copy size={14} />{/if}</button>{/if}
          {:else}<p class="dots"><i></i><i></i><i></i></p>{/if}
        </div>
      {/each}
    </div>
  {/if}

  {#if sure}
    <div class="sure"><TriangleAlert size={16} /><span>{sure.label}?</span><button class="btn" onclick={() => (sure = null)}>Cancel</button><button class="btn red" onclick={() => sure && act(sure)}>Yes</button></div>
  {/if}
  {#if err}<p class="err">{err}</p>{:else if did}<p class="did"><Check size={14} /> {did}</p>{/if}

  {#if rows.length}
    <ul bind:this={list}>
      {#each rows as r, i (r.key)}
        <li><button class="row" class:sel={i === sel} class:big={r.kind === 'answer'} onmousemove={(e) => { if (e.movementX || e.movementY) sel = i }} onclick={(e) => r.run(e.ctrlKey)}>
          <span class="ico {r.kind}">
            {#if r.kind === 'app'}<img src={iconUrl(r.icon!, 48)} alt="" onerror={hideIcon} />
            {:else if r.kind === 'file' && r.folder}<Folder size={18} />
            {:else if r.kind === 'file' && r.pic}<img class="pic" src="http://thumb.localhost/{encodeURIComponent(r.icon!)}?w=96" alt="" onerror={hideIcon} />
            {:else if r.kind === 'file'}<img src={iconUrl(r.icon!, 32)} alt="" onerror={hideIcon} />
            {:else if r.kind === 'answer'}{#if r.icon === 'weather'}<CloudSun size={20} />{:else}<Calculator size={19} />{/if}
            {:else if r.kind === 'action'}<Zap size={17} />
            {:else if r.kind === 'setting'}<Settings2 size={17} />
            {:else if r.kind === 'widget'}<LayoutGrid size={17} />
            {:else if r.kind === 'ai'}<Sparkles size={17} />
            {:else}<Globe size={17} />{/if}
          </span>
          <span class="tx"><strong>{r.name}</strong><small>{r.sub}</small></span>
          {#if i === sel}<span class="hint">{copied === r.key ? 'Copied' : r.hint}</span>{/if}
        </button></li>
      {/each}
    </ul>
  {:else if !turns.length && !setup}
    <div class="tips">{#each ['100 usd to eur', 'volume 30', '15% of 240', 'weather', 'timer 10', ai ? 'make it dark and mute my mic' : 'dark mode'] as t}<button onclick={() => { q = t; input?.focus() }}>{t}</button>{/each}</div>
  {/if}
</div>

<style>
  .ak { width: 500px; max-height: 640px; padding: 14px; display: flex; flex-direction: column; gap: 10px; }
  p { margin: 0; }
  .bar { display: flex; align-items: center; gap: 10px; height: 46px; padding: 0 7px 0 14px; border-radius: 14px; background: var(--surface); border: 1px solid var(--border); color: var(--fg-3); flex: none; }
  .bar:focus-within { border-color: var(--accent); }
  .bar input { flex: 1; min-width: 0; background: none; border: 0; outline: none; color: var(--fg); font-size: 15px; }
  .ic { width: 30px; height: 30px; border-radius: 9px; display: grid; place-items: center; color: var(--fg-3); flex: none; }
  .ic:hover, .ic.on { background: var(--surface-hover); color: var(--fg); }
  ul { list-style: none; margin: 0; padding: 0; display: flex; flex-direction: column; gap: 2px; overflow-y: auto; min-height: 0; }
  .row { width: 100%; display: flex; align-items: center; gap: 12px; padding: 7px 10px 7px 8px; border-radius: 12px; text-align: left; }
  .row.sel { background: var(--surface-hover); }
  .ico { width: 36px; height: 36px; border-radius: 10px; display: grid; place-items: center; flex: none; color: var(--fg-2); background: var(--surface); overflow: hidden; }
  .ico.app { background: none; }
  .ico img { width: 26px; height: 26px; object-fit: contain; }
  .ico img.pic { width: 100%; height: 100%; object-fit: cover; }
  .ico.ai, .ico.answer, .ico.action { color: var(--accent); background: color-mix(in srgb, var(--accent) 17%, transparent); }
  .tx { flex: 1; min-width: 0; display: flex; flex-direction: column; gap: 1px; }
  .tx strong { font-size: 13.5px; font-weight: 600; white-space: nowrap; overflow: hidden; text-overflow: ellipsis; }
  .tx small { font-size: 11.5px; color: var(--fg-3); white-space: nowrap; overflow: hidden; text-overflow: ellipsis; }
  .big .tx strong { font: 600 21px/1.2 var(--font-display); font-variant-numeric: tabular-nums; }
  .hint { flex: none; padding: 4px 11px; border-radius: 13px; background: var(--accent); color: #fff; font-size: 12px; font-weight: 600; }
  .box { padding: 13px 14px; border-radius: 14px; background: var(--surface); display: flex; flex-direction: column; gap: 10px; font-size: 12.5px; line-height: 1.5; color: var(--fg-2); }
  .box b { color: var(--fg); }
  .dim { color: var(--fg-3); overflow-wrap: anywhere; }
  .f { display: flex; align-items: center; gap: 9px; }
  .f input, .f select { flex: 1; min-width: 0; padding: 7px 10px; border-radius: 9px; border: 1px solid var(--border); background: var(--surface); color: var(--fg); outline: none; }
  .f select option { background: #222226; }
  .f input:focus { border-color: var(--accent); }
  .btn { padding: 7px 13px; border-radius: 9px; background: var(--surface-hover); font-size: 12.5px; white-space: nowrap; }
  .btn:hover { background: var(--surface-press); }
  .btn.red { background: var(--danger); color: #fff; }
  .chat { display: flex; flex-direction: column; gap: 14px; overflow-y: auto; min-height: 60px; max-height: 340px; padding: 2px 4px; user-select: text; flex: 0 1 auto; }
  .turn { display: flex; flex-direction: column; align-items: flex-start; gap: 7px; }
  .me { align-self: flex-end; max-width: 85%; padding: 8px 13px; border-radius: 16px; background: var(--accent); color: #fff; font-size: 13.5px; overflow-wrap: anywhere; }
  .a { font-size: 14px; line-height: 1.55; white-space: pre-wrap; overflow-wrap: anywhere; max-width: 94%; }
  .cp { margin: -4px 0 0 -8px; }
  .did { display: flex; align-items: center; gap: 8px; font-size: 13.5px; color: var(--fg); }
  .did :global(svg) { color: var(--good); flex: none; }
  .err { font-size: 12.5px; color: var(--danger); overflow-wrap: anywhere; }
  .sure { display: flex; align-items: center; gap: 10px; padding: 10px 12px; border-radius: 14px; background: color-mix(in srgb, var(--danger) 16%, transparent); font-size: 13.5px; font-weight: 600; }
  .sure span { flex: 1; }
  .sure :global(svg) { color: var(--danger); flex: none; }
  .dots { display: flex; gap: 5px; height: 20px; align-items: center; }
  .dots i { width: 7px; height: 7px; border-radius: 4px; background: var(--fg-3); animation: blink 1s infinite alternate; }
  .dots i:nth-child(2) { animation-delay: 0.2s; }
  .dots i:nth-child(3) { animation-delay: 0.4s; }
  @keyframes blink { to { opacity: 0.25; } }
  .tips { display: flex; flex-wrap: wrap; gap: 7px; }
  .tips button { padding: 7px 13px; border-radius: 16px; background: var(--surface); font-size: 12.5px; color: var(--fg-2); }
  .tips button:hover { background: var(--surface-hover); color: var(--fg); }
</style>
