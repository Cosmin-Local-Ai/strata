<script lang="ts">
  // Notes: list + editor. Plain text, saved as you type (debounced), never leaves the PC.
  import { Check, Copy, Plus, Trash2 } from '@lucide/svelte'
  import { dataFile } from '../../lib/stores.svelte'
  import type { CardProps } from '../types'
  import { noteText, ts, type Note, type NotesFile } from './notes'

  let { }: CardProps = $props()
  const data = dataFile<NotesFile>('notes', { notes: [] })
  const sorted = $derived(data.value.manual ? data.value.notes : [...data.value.notes].sort((a, b) => ts(b) - ts(a)))
  const keep = $derived(data.value.manual ? { manual: true } : {})
  let selected = $state<string | null>(null)
  const current = $derived(sorted.find((n) => n.id === selected) ?? sorted[0])
  let text = $state('')
  let title = $state('')
  let timer: ReturnType<typeof setTimeout> | undefined

  $effect(() => { if (current) { text = noteText(current); title = current.title } })

  function persist(patch: Partial<Note>) {
    if (!current) return
    const id = current.id
    clearTimeout(timer)
    timer = setTimeout(() => {
      const notes = data.value.notes.map((n) => (n.id === id ? { ...n, ...patch, html: undefined, updated: Date.now() } : n))
      data.save({ notes, ...keep })
    }, 350)
  }
  function add() {
    const n: Note = { id: 'n' + Date.now(), title: 'New note', text: '', updated: Date.now() }
    data.save({ notes: [n, ...data.value.notes], ...keep })
    selected = n.id
  }
  let copied = $state(false)
  async function copy() {
    await navigator.clipboard.writeText(text)
    copied = true
    setTimeout(() => (copied = false), 1200)
  }
  // ---- reorder: hold a note ~1.5 s (a bar fills while you hold), then drag it up or down, like projects.
  const HOLD = 1500
  let holding = $state<string | null>(null), dragId = $state<string | null>(null), order = $state<Note[] | null>(null)
  const shown = $derived(order ?? sorted)
  const rows: Record<string, HTMLLIElement> = {}
  let holdTimer: ReturnType<typeof setTimeout> | undefined, start = { x: 0, y: 0 }, dragged = false
  function down(e: PointerEvent, n: Note) {
    dragged = false
    if (e.button !== 0 || sorted.length < 2) return
    const el = e.currentTarget as HTMLElement, id = e.pointerId
    start = { x: e.clientX, y: e.clientY }; holding = n.id
    holdTimer = setTimeout(() => { holding = null; dragId = n.id; dragged = true; order = [...sorted]; el.setPointerCapture(id) }, HOLD)
  }
  function move(e: PointerEvent) {
    if (holding && Math.hypot(e.clientX - start.x, e.clientY - start.y) > 6) cancelHold()
    if (!dragId || !order) return
    const from = order.findIndex((n) => n.id === dragId)
    let to = order.length - 1
    for (let i = 0; i < order.length; i++) {
      const r = rows[order[i].id]?.getBoundingClientRect()
      if (r && e.clientY < r.top + r.height / 2) { to = i; break }
    }
    if (to > from && to < order.length - 1) to--
    if (to !== from) { const next = [...order]; const [m] = next.splice(from, 1); next.splice(to, 0, m); order = next }
  }
  function up() {
    cancelHold()
    if (dragId && order) data.save({ notes: $state.snapshot(order) as Note[], manual: true })
    dragId = null; order = null
  }
  function cancelHold() { clearTimeout(holdTimer); holding = null }
  function remove(n: Note) {
    data.save({ notes: data.value.notes.filter((x) => x.id !== n.id), ...keep })
    if (selected === n.id) selected = null
  }
</script>

<div class="notes">
  <aside>
    <button class="new" onclick={add}><Plus size={14} /> New note</button>
    <ul>
      {#each shown as n (n.id)}
        <li class:sel={current?.id === n.id} class:holding={holding === n.id} class:dragging={dragId === n.id} bind:this={rows[n.id]} style="--hold:{HOLD}ms"
            onpointerdown={(e) => down(e, n)} onpointermove={move} onpointerup={up} onpointercancel={up} title={sorted.length > 1 ? 'Hold to move up or down' : undefined}>
          <button onclick={() => { if (!dragged) selected = n.id }}>
            <strong>{n.title || 'Untitled'}</strong>
            <span>{noteText(n).slice(0, 60) || 'Empty'}</span>
          </button>
        </li>
      {/each}
    </ul>
    {#if sorted.length > 1}<p class="hint">Hold a note, then drag to reorder.</p>{/if}
  </aside>
  <section>
    {#if current}
      <div class="head">
        <input class="title" bind:value={title} oninput={() => persist({ title })} />
        <button class="icon copy" title="Copy to clipboard" onclick={copy}>{#if copied}<Check size={15} />{:else}<Copy size={15} />{/if}</button>
        <button class="icon del" title="Delete note" onclick={() => remove(current)}><Trash2 size={15} /></button>
      </div>
      <textarea bind:value={text} oninput={() => persist({ text })} spellcheck="true"></textarea>
    {:else}
      <p class="empty">No notes yet.</p>
    {/if}
  </section>
</div>

<style>
  .notes { display: flex; width: 560px; height: 360px; }
  aside { width: 200px; border-right: 1px solid var(--border); display: flex; flex-direction: column; padding: 10px 6px; gap: 6px; }
  .new { display: flex; align-items: center; gap: 6px; padding: 6px 8px; border-radius: 8px; color: var(--accent); }
  .new:hover { background: var(--surface-hover); }
  ul { list-style: none; margin: 0; padding: 0 2px 0 0; overflow-y: auto; flex: 1; min-height: 0; }
  li { position: relative; border-radius: 8px; touch-action: none; }
  li.holding::after { content: ''; position: absolute; left: 8px; right: 8px; bottom: 1px; height: 2px; border-radius: 1px; background: var(--accent);
                      transform-origin: left; animation: hold var(--hold) linear forwards; }
  @keyframes hold { from { transform: scaleX(0); } }
  li.dragging { background: var(--surface-press); box-shadow: 0 6px 18px rgba(0, 0, 0, 0.35); z-index: 2; }
  .hint { margin: 0; padding: 0 8px; font-size: 11px; color: var(--fg-3); }
  li button { width: 100%; text-align: left; padding: 7px 8px; border-radius: 8px; display: flex; flex-direction: column; gap: 2px; }
  li button:hover { background: var(--surface-hover); }
  li.sel button { background: var(--surface-press); }
  li strong { font-weight: 600; font-size: 12.5px; white-space: nowrap; overflow: hidden; text-overflow: ellipsis; }
  li span { font-size: 11.5px; color: var(--fg-3); white-space: nowrap; overflow: hidden; text-overflow: ellipsis; }
  section { flex: 1; display: flex; flex-direction: column; padding: 12px; gap: 8px; }
  .head { display: flex; gap: 8px; align-items: center; }
  .title { flex: 1; background: none; border: 0; outline: none; font: 600 16px var(--font-display); }
  .icon { padding: 6px; border-radius: 8px; color: var(--fg-2); }
  .icon:hover { background: var(--surface-hover); color: var(--fg); }
  .icon.del:hover { color: var(--danger); }
  textarea { flex: 1; resize: none; background: none; border: 0; outline: none; line-height: 1.5; color: var(--fg); }
  .empty { color: var(--fg-2); }
</style>
