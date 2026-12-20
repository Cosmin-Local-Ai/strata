<script lang="ts">
  // Network card: speed now with a two-minute chart, ping to the router and the internet (which of the
  // two is slow?), data used today and this week, and a speed test on request.
  import { ArrowDown, ArrowUp, Check, Copy, Gauge, Globe, Router } from '@lucide/svelte'
  import { invoke } from '@tauri-apps/api/core'
  import { listen } from '@tauri-apps/api/event'
  import NetChart from './NetChart.svelte'
  import { rate, stats } from './stats.svelte'

  type Ping = { router: number | null; internet: number | null; has_router: boolean; ip: string; adapter: string; wifi: boolean }
  type Used = { down: number; up: number }
  const s = $derived(stats.value)

  // ---- ping, every 2 s while the card is open; the last 15 answers give the typical time and the losses.
  let pings = $state<Ping[]>([])
  const last = $derived(pings[pings.length - 1])
  $effect(() => {
    let on = true
    const next = async () => { const p = await invoke<Ping>('net_ping').catch(() => null); if (!on) return; if (p) pings = [...pings, p].slice(-15); setTimeout(next, 2000) }
    next()
    return () => { on = false }
  })
  function sum(key: 'router' | 'internet') {
    const ok = pings.map((p) => p[key]).filter((v): v is number => v !== null).sort((a, b) => a - b)
    return { ms: ok.length ? ok[Math.floor(ok.length / 2)] : null, lost: pings.length ? 1 - ok.length / pings.length : 0 }
  }
  const router = $derived(sum('router')), net = $derived(sum('internet'))
  const ms = (v: number | null) => (v === null ? 'No answer' : v < 10 ? `${v.toFixed(1)} ms` : `${Math.round(v)} ms`)
  const grade = (v: { ms: number | null; lost: number }, good: number, fair: number) => v.ms === null || v.lost > 0.2 ? 'bad' : v.ms > fair || v.lost > 0 ? 'fair' : v.ms > good ? 'fair' : 'good'
  const rG = $derived(grade(router, 8, 30)), nG = $derived(grade(net, 50, 120))
  const link = $derived(last?.wifi ? 'Wi-Fi' : 'cable')
  const verdict = $derived.by(() => {
    if (pings.length < 3) return 'Checking your connection…'
    // Some routers never answer pings: then only the internet side says anything.
    const silent = router.ms === null && net.ms !== null
    if (net.ms === null) return router.ms === null ? `No connection: check the ${link} and the router` : 'The router answers, the internet does not: the problem is outside your home'
    if (!silent && rG === 'bad') return `Answers from the router get lost: the ${link} is the weak link`
    if (nG === 'good') return 'Everything looks good'
    if (!silent && rG === 'fair') return `The way to your router is slow: try ${last?.wifi ? 'moving closer or using a cable' : 'another cable or port'}`
    return 'Your home network is fine; the internet side is slow right now'
  })

  // ---- data used
  let days = $state<Record<string, Used>>({})
  $effect(() => { const load = () => invoke<Record<string, Used>>('net_usage').then((d) => (days = d)); load(); const t = setInterval(load, 4000); return () => clearInterval(t) })
  const week = $derived(Array.from({ length: 7 }, (_, i) => {
    const d = new Date(); d.setDate(d.getDate() - 6 + i)
    const k = `${d.getFullYear()}-${String(d.getMonth() + 1).padStart(2, '0')}-${String(d.getDate()).padStart(2, '0')}`
    const u = days[k] ?? { down: 0, up: 0 }
    return { k, name: d.toLocaleDateString([], { weekday: 'narrow' }), full: d.toLocaleDateString([], { weekday: 'long' }), n: u.down + u.up, ...u }
  }))
  const most = $derived(Math.max(1, ...week.map((d) => d.n)))
  const bytes = (b: number) => b >= 1e9 ? `${(b / 1e9).toFixed(b >= 1e10 ? 0 : 1)} GB` : b >= 1e6 ? `${Math.round(b / 1e6)} MB` : `${Math.round(b / 1e3)} KB`

  // ---- speed test
  let test = $state<{ phase: 'down' | 'up' | 'done'; down: number; up: number } | null>(null), err = $state('')
  async function run() {
    err = ''; test = { phase: 'down', down: 0, up: 0 }
    const un = await listen<{ phase: 'down' | 'up'; mbps: number }>('net:speed', (e) => { if (test && test.phase !== 'done') { test.phase = e.payload.phase; test[e.payload.phase] = e.payload.mbps } })
    try { const [down, up] = await invoke<[number, number]>('net_speed_test'); test = { phase: 'done', down, up } } catch (e) { err = String(e); test = null } finally { un() }
  }
  const mbps = (v: number) => (v >= 100 ? Math.round(v) : v.toFixed(1))

  let copied = $state(false)
  async function copy() { if (!last?.ip) return; await navigator.clipboard.writeText(last.ip); copied = true; setTimeout(() => (copied = false), 1200) }
</script>

<div class="net">
  <div class="now">
    <span><i><ArrowDown size={17} /></i><span><small>Download</small><b>{rate(s?.netDown ?? 0)}</b></span></span>
    <span class="u"><i><ArrowUp size={17} /></i><span><small>Upload</small><b>{rate(s?.netUp ?? 0)}</b></span></span>
  </div>
  <div class="plot"><NetChart down={stats.down} up={stats.up} line={2.5} /></div>
  <div class="peaks"><span>Last 2 minutes</span><span>Peak <b>{rate(Math.max(0, ...stats.down))}</b> down, <b>{rate(Math.max(0, ...stats.up))}</b> up</span></div>

  <div class="box">
    <div class="hops">
      <span class="hop {rG}"><Router size={17} /><span><small>Router</small><b>{pings.length ? (last?.has_router ? ms(router.ms) : 'None') : '…'}</b></span></span>
      <span class="hop {nG}"><Globe size={17} /><span><small>Internet</small><b>{pings.length ? ms(net.ms) : '…'}</b></span></span>
      <button class="ip" title="Copy this PC's address ({last?.adapter ?? ''})" onclick={copy}><span><small>This PC</small><b>{last?.ip || '…'}</b></span>{#if copied}<Check size={14} />{:else}<Copy size={14} />{/if}</button>
    </div>
    <p>{verdict}</p>
  </div>

  <div class="two">
    <div class="box use">
      <small>Used today</small><b>{bytes(week[6].n)}</b>
      <div class="bars">{#each week as d, i (d.k)}<span title="{d.full}: {bytes(d.down)} down, {bytes(d.up)} up"><i class:today={i === 6} style="height:{Math.max(4, (d.n / most) * 100)}%"></i><small>{d.name}</small></span>{/each}</div>
    </div>
    <div class="box speed">
      <small>Speed test</small>
      {#if test}
        <div class="res"><span class:live={test.phase === 'down'}><ArrowDown size={14} /><b>{mbps(test.down)}</b></span><span class="u" class:live={test.phase === 'up'}><ArrowUp size={14} /><b>{test.phase === 'down' ? '–' : mbps(test.up)}</b></span><small>Mbps</small></div>
      {:else}<p>{err || 'Takes 10 seconds and uses real data, more on a faster line.'}</p>{/if}
      <button class="go" disabled={!!test && test.phase !== 'done'} onclick={run}><Gauge size={14} /> {test && test.phase !== 'done' ? (test.phase === 'down' ? 'Downloading…' : 'Uploading…') : test ? 'Test again' : 'Start'}</button>
    </div>
  </div>
</div>

<style>
  .net { width: 460px; display: flex; flex-direction: column; gap: 12px; }
  small { font-size: 11.5px; color: var(--fg-3); }
  b { font-variant-numeric: tabular-nums; }
  .now { display: grid; grid-template-columns: 1fr 1fr; gap: 10px; }
  .now > span { display: flex; align-items: center; gap: 11px; }
  .now > span > span { display: flex; flex-direction: column; }
  .now i { width: 38px; height: 38px; border-radius: 12px; display: grid; place-items: center; color: var(--accent); background: color-mix(in srgb, var(--accent) 18%, transparent); }
  .now .u i { color: #64d2ff; background: color-mix(in srgb, #64d2ff 18%, transparent); }
  .now b { font: 600 21px var(--font-display); }
  .plot { height: 170px; border-radius: 18px; overflow: hidden; background: var(--surface); }
  .peaks { display: flex; justify-content: space-between; margin-top: -4px; font-size: 12px; color: var(--fg-3); }
  .peaks b { color: var(--fg-2); font-weight: 600; }
  .box { padding: 12px 14px; border-radius: 16px; background: var(--surface); display: flex; flex-direction: column; gap: 8px; }
  .hops { display: grid; grid-template-columns: 1fr 1fr 1.25fr; gap: 10px; }
  .hop, .ip { display: flex; align-items: center; gap: 9px; text-align: left; }
  .hop > span, .ip > span { display: flex; flex-direction: column; min-width: 0; }
  .hop b, .ip b { font-size: 13.5px; white-space: nowrap; }
  .ip { justify-content: space-between; color: var(--fg-2); border-radius: 10px; margin: -5px -7px; padding: 5px 7px; }
  .ip:hover { background: var(--surface-hover); color: var(--fg); }
  .good { color: var(--good); } .fair { color: #ff9f0a; } .bad { color: var(--danger); }
  .hop b { color: var(--fg); }
  .box p { margin: 0; font-size: 12.5px; line-height: 1.4; color: var(--fg-2); }
  .two { display: grid; grid-template-columns: 1.15fr 1fr; gap: 12px; }
  .use > b { font: 600 19px var(--font-display); margin-top: -6px; }
  .bars { display: flex; gap: 5px; height: 62px; }
  .bars span { flex: 1; display: flex; flex-direction: column; justify-content: flex-end; align-items: center; gap: 3px; height: 100%; }
  .bars i { width: 100%; border-radius: 6px; background: var(--surface-press); min-height: 4px; flex: 0 1 auto; }
  .bars i.today { background: var(--accent); }
  .bars small { font-size: 10.5px; line-height: 1.2; }
  .speed { justify-content: space-between; }
  .res { display: flex; align-items: baseline; gap: 10px; }
  .res span { display: inline-flex; align-items: baseline; gap: 3px; color: var(--accent); }
  .res .u { color: #64d2ff; }
  .res b { font: 600 22px var(--font-display); color: var(--fg); }
  .res .live b { opacity: 0.75; }
  .go { display: inline-flex; align-items: center; justify-content: center; gap: 7px; padding: 8px 12px; border-radius: 18px; background: var(--accent); color: #fff; font-weight: 600; font-size: 12.5px; transition: filter var(--t-fast), opacity var(--t-fast); }
  .go:hover:not(:disabled) { filter: brightness(1.12); }
  .go:disabled { opacity: 0.6; }
</style>
