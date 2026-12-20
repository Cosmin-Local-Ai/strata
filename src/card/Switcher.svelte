<script lang="ts">
  // Alt+Tab in 3D: your windows stand on a ring, the selected one faces you; each Tab turns the ring.
  // Below it a strip shows every open window at once, so nothing is hidden behind the others.
  // Keys arrive through the native hook (shell/switcher.rs); this page only draws and takes clicks.
  import { X } from '@lucide/svelte'
  import { invoke } from '@tauri-apps/api/core'
  import { listen } from '@tauri-apps/api/event'
  import { onMount, tick } from 'svelte'
  import { iconUrl } from '../lib/ipc'

  type Win = { hwnd: number; title: string; exe: string; aumid: string; minimized: boolean; w: number; h: number }
  type View = { items: Win[]; index: number; gen: number }
  let view = $state<View | null>(null)
  let vw = $state(window.innerWidth), vh = $state(window.innerHeight)
  // Where the ring stands (a window's number; not whole while it turns) and where it is going.
  let pos = $state(0)
  let aim = 0, speed = 0, raf = 0, before = 0
  let noShot = $state<Record<number, boolean>>({})

  const n = $derived(view?.items.length ?? 0)
  const front = $derived(view?.items[view.index])
  const icon = (w: Win) => (w.aumid.includes('!') ? `shell:AppsFolder\\${w.aumid}` : w.exe)

  /** Steps from the front, the short way round. */
  function offset(i: number) { let d = i - pos; d -= n * Math.round(d / n); return d }
  // Height of the front window: about half the screen, or what leaves room for the neighbours. The numbers
  // are how far the ring reaches to each side (in front-window heights, perspective included) with 0 to 3
  // windows there, so a 16-inch laptop fills its screen as well as an ultrawide does.
  const side = $derived(Math.min(3, Math.floor(n / 2)))
  const H = $derived(Math.min(vh * 0.46, (vw * 0.5) / [0.95, 1.6, 1.95, 2.1][side]))
  // The strip: as tall as fits, in one row, or two when there are many windows.
  const ratio = (w: Win) => Math.max(0.6, Math.min(2.2, w.w / w.h))
  const GAP = 14
  const strip = $derived.by(() => {
    const sum = view?.items.reduce((t, w) => t + ratio(w), 0) ?? 1, most = Math.max(84, Math.min(230, vh * 0.16))
    const fit = (rows: number) => Math.min(most, (vw * 0.9 - (GAP * n) / rows) / (sum / rows + (rows > 1 ? 1 : 0)))
    const one = fit(1)
    return one >= 84 || n < 4 ? { h: one, rows: 1 } : { h: Math.min(fit(2), vh * 0.115), rows: 2 }
  })
  // Ring, title and strip together sit in the middle of the screen.
  const mid = $derived((vh - (H + 168 + strip.rows * (strip.h + 42))) / 2 + H / 2)
  // Every window keeps its own shape: wide ones are as wide as fits and lower, none are cut off.
  const shape = (w: Win) => { const r = w.w / w.h, width = H * Math.max(0.4, Math.min(1.75, r)); return { width, height: Math.max(H * 0.3, Math.min(H, width / r)) } }
  function place(i: number, w: Win) {
    const d = offset(i), a = Math.abs(d), s = Math.sign(d), { width, height } = shape(w)
    const near = Math.min(1, a), far = Math.max(0, a - 1)
    const x = s * H * (1.2 * near + 0.62 * far), z = -H * (0.75 * near + 0.42 * far), turn = -s * 48 * near
    const fade = Math.max(0, Math.min(1, 3.6 - a)) * (n > 2 ? Math.max(0, Math.min(1, (n / 2 - a) * 4 + (n % 2 ? 0 : 1))) : 1)
    return `width:${width}px;height:${height}px;margin:${-height / 2}px 0 0 ${-width / 2}px;transform:translate3d(${x}px,0,${z}px) rotateY(${turn}deg);` +
      `z-index:${100 - Math.round(a * 10)};opacity:${fade};visibility:${fade < 0.02 ? 'hidden' : 'visible'};--shade:${Math.min(0.6, a * 0.34)};--front:${Math.max(0, 1 - a * 2)}`
  }

  function turn(t: number) {
    const dt = Math.min(0.032, (t - before) / 1000 || 0.016)
    before = t
    // A critically damped spring: quick, no overshoot.
    speed += (-190 * (pos - aim) - 27 * speed) * dt
    pos += speed * dt
    if (Math.abs(pos - aim) < 0.002 && Math.abs(speed) < 0.02) { pos = aim; speed = 0; raf = 0; return }
    raf = requestAnimationFrame(turn)
  }
  function goTo(i: number, at = false) {
    if (!n) return
    let d = (i - aim) % n
    if (d > n / 2) d -= n
    if (d < -n / 2) d += n
    aim += d
    if (at) { pos = aim; speed = 0; return }
    if (!raf) { before = performance.now(); raf = requestAnimationFrame(turn) }
  }

  async function open(v: View) {
    const same = view?.gen === v.gen
    view = v
    vw = window.innerWidth; vh = window.innerHeight
    if (same) { await tick(); goTo(v.index); return }
    noShot = {}
    // Start one window back, so the ring is already turning as it appears.
    cancelAnimationFrame(raf); raf = 0; speed = 0
    aim = pos = v.items[0] && v.index === 1 ? 0 : v.index
    await tick()
    goTo(v.index)
    setTimeout(() => requestAnimationFrame(() => invoke('switcher_ready')), 16)
  }
  onMount(() => {
    const subs = [
      listen<View>('switcher:open', (e) => open(e.payload)),
      listen<number>('switcher:index', (e) => { if (view) { view.index = e.payload; goTo(e.payload) } }),
      listen('switcher:close', () => { cancelAnimationFrame(raf); raf = 0; view = null }),
    ]
    // First use: the window may have been created for this very press.
    invoke<View>('switcher_view').then((v) => { if (v.items.length && !view) open(v) })
    const size = () => { vw = window.innerWidth; vh = window.innerHeight }
    window.addEventListener('resize', size)
    return () => { subs.forEach((p) => p.then((f) => f())); window.removeEventListener('resize', size) }
  })
  const shot = (w: Win) => `http://shot.localhost/${w.hwnd}?w=${shotWidth(w)}&g=${view?.gen}`
  // The wheel turns the ring: one window per notch; a touchpad's small steps are added up first.
  let rolled = 0, rolledAt = 0
  function wheel(e: WheelEvent) {
    e.preventDefault()
    if (e.timeStamp - rolledAt > 250) rolled = 0
    rolledAt = e.timeStamp
    rolled += (Math.abs(e.deltaY) >= Math.abs(e.deltaX) ? e.deltaY : e.deltaX) * (e.deltaMode === 1 ? 33 : 1)
    if (Math.abs(rolled) < 50) return
    invoke('switcher_step', { by: Math.sign(rolled) })
    rolled = 0
  }
  // Only real movement: the browser also reports the pointer when something appears under it.
  const hover = (e: MouseEvent, i: number) => { if ((e.movementX || e.movementY) && i !== view?.index) invoke('switcher_pick', { index: i, commit: false }) }
  // As many pixels as the window covers when it faces you, so it's sharp.
  const shotWidth = (w: Win) => Math.ceil(shape(w).width * (window.devicePixelRatio || 1))
</script>

{#if view && n}
  {#key view.gen}
    <div class="sw" role="presentation" onclick={() => invoke('switcher_cancel')} onwheel={wheel}>
      <div class="ring" style="perspective:{H * 3.6}px;perspective-origin:50% {mid + H * 0.04}px;--mid:{mid}px">
        {#each view.items as w, i (w.hwnd)}
          <div class="pane" style={place(i, w)} role="button" tabindex="-1" onkeydown={() => {}}
               onclick={(e) => { e.stopPropagation(); invoke('switcher_pick', { index: i, commit: true }) }}
               onauxclick={(e) => { if (e.button === 1) invoke('switcher_close', { index: i }) }}>
            {#if !noShot[w.hwnd]}
              <img class="shot" src={shot(w)} alt="" draggable="false" onerror={() => (noShot[w.hwnd] = true)} />
            {/if}
            <span class="blank" class:under={!noShot[w.hwnd]}><img src={iconUrl(icon(w), 128)} alt="" draggable="false" />{#if w.minimized}<small>Minimised</small>{/if}</span>
            <i class="shade"></i>
            {#if i === view.index}<button class="x" aria-label="Close window" onclick={(e) => { e.stopPropagation(); invoke('switcher_close', { index: i }) }}><X size={15} /></button>{/if}
          </div>
        {/each}
      </div>
      <div class="under-ring" style="top:{mid + H / 2 + 22}px">
        <div class="title">{#if front}<img src={iconUrl(icon(front), 64)} alt="" /><span>{front.title}</span>{/if}</div>
        <div class="icons" role="presentation" onclick={(e) => e.stopPropagation()}>
          {#each view.items as w, i (w.hwnd)}
            <button class:on={i === view.index} title={w.title} onmousemove={(e) => hover(e, i)} onclick={() => invoke('switcher_pick', { index: i, commit: true })}>
              <img src={iconUrl(icon(w), 64)} alt="" draggable="false" />
            </button>
          {/each}
        </div>
        <div class="row" role="presentation" onclick={(e) => e.stopPropagation()}>
          {#each view.items as w, i (w.hwnd)}
            <button class:on={i === view.index} title={w.title} onmousemove={(e) => hover(e, i)} onclick={() => invoke('switcher_pick', { index: i, commit: true })}>
              <span class="mini" style="height:{strip.h}px;width:{strip.h * ratio(w)}px">
                {#if noShot[w.hwnd]}<img class="ic" src={iconUrl(icon(w), 96)} alt="" draggable="false" />{:else}<img class="pic" src={shot(w)} alt="" draggable="false" />{/if}
              </span>
              <span class="nm" style="max-width:{strip.h * ratio(w)}px">{w.title}</span>
            </button>
          {/each}
        </div>
      </div>
    </div>
  {/key}
{/if}

<style>
  :global(html), :global(body) { background: transparent !important; overflow: hidden; }
  .sw { position: fixed; inset: 0; color: #fff; animation: in 130ms var(--ease-out); background: radial-gradient(ellipse 62% 78% at 50% 50%, rgba(0, 0, 0, 0.72), rgba(0, 0, 0, 0.42) 62%, rgba(0, 0, 0, 0.24)); }
  @keyframes in { from { opacity: 0; } }
  .ring { position: absolute; inset: 0; }
  .pane { position: absolute; left: 50%; top: var(--mid); border-radius: 14px; background: #1b1b20; will-change: transform, opacity; overflow: hidden;
          box-shadow: 0 0 0 calc(1px + 3px * var(--front)) rgba(255, 255, 255, calc(0.16 + 0.6 * var(--front))), 0 24px 60px rgba(0, 0, 0, 0.5); }
  .shot { position: absolute; inset: 0; width: 100%; height: 100%; object-fit: fill; z-index: 1; }
  .blank { position: absolute; inset: 0; display: flex; flex-direction: column; gap: 12px; align-items: center; justify-content: center; background: linear-gradient(160deg, #2b2b33, #17171b); }
  .blank img { width: 84px; height: 84px; object-fit: contain; }
  .blank small { font-size: 13px; color: rgba(255, 255, 255, 0.6); }
  .shade { position: absolute; inset: 0; z-index: 2; background: #000; opacity: var(--shade); pointer-events: none; }
  .x { position: absolute; top: 10px; right: 10px; z-index: 3; width: 30px; height: 30px; border-radius: 15px; display: grid; place-items: center; background: rgba(20, 20, 24, 0.82); color: #fff; opacity: 0; transition: opacity var(--t-fast), background var(--t-fast); }
  .pane:hover .x { opacity: 1; }
  .x:hover { background: var(--danger); }
  .under-ring { position: absolute; left: 0; right: 0; display: flex; flex-direction: column; align-items: center; gap: 16px; }
  .title { display: flex; align-items: center; justify-content: center; gap: 12px; max-width: 60vw; font: 600 22px var(--font-display); text-shadow: 0 1px 8px rgba(0, 0, 0, 0.8); }
  .title img { width: 30px; height: 30px; object-fit: contain; }
  .title span { white-space: nowrap; overflow: hidden; text-overflow: ellipsis; }
  .row { display: flex; flex-wrap: wrap; justify-content: center; gap: 4px; max-width: 94vw; }
  .row button { padding: 5px; border-radius: 14px; display: flex; flex-direction: column; align-items: center; gap: 6px; transition: background var(--t-fast); }
  .row button.on { background: rgba(255, 255, 255, 0.2); box-shadow: 0 0 0 2px rgba(255, 255, 255, 0.75); }
  .mini { display: grid; place-items: center; border-radius: 10px; overflow: hidden; background: linear-gradient(160deg, #2b2b33, #17171b); box-shadow: 0 0 0 1px rgba(255, 255, 255, 0.12); }
  .mini .pic { width: 100%; height: 100%; object-fit: contain; }
  .mini .ic { width: 44px; height: 44px; object-fit: contain; }
  .nm { font-size: 12.5px; line-height: 18px; color: rgba(255, 255, 255, 0.85); text-shadow: 0 1px 6px rgba(0, 0, 0, 0.9); white-space: nowrap; overflow: hidden; text-overflow: ellipsis; }
  .icons { display: flex; flex-wrap: wrap; justify-content: center; gap: 4px; max-width: 80vw; padding: 7px; border-radius: 18px; background: rgba(20, 20, 24, 0.82); box-shadow: inset 0 0 0 1px rgba(255, 255, 255, 0.09); }
  .icons button { width: 44px; height: 44px; border-radius: 12px; display: grid; place-items: center; }
  .icons button.on { background: rgba(255, 255, 255, 0.17); }
  .icons img { width: 28px; height: 28px; object-fit: contain; }
</style>
