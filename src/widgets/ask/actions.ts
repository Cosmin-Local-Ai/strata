// What Ask can do on this PC. One list serves both ways in: typed commands ("volume 30", matched here,
// no AI) and the local AI, which may only name an action from this list. Anything that ends your
// session or deletes something asks again before it runs.
import { invoke } from '@tauri-apps/api/core'
import { ipc, type Settings } from '../../lib/ipc'
import type { Note, NotesFile } from '../notes/notes'

export type Act = { id: string; label: string; done: string; confirm?: boolean; run: () => Promise<unknown> }
type Todo = { id: string; text: string; done: boolean; time?: string }
export type AiCall = { action?: string; value?: unknown }

const toggle = (id: string, on: boolean) => invoke('toggle_set', { id, on })
const pct = (v: unknown) => { const n = Math.round(Number(v)); return Number.isFinite(n) ? Math.max(0, Math.min(100, n)) : null }
const isOn = (v: unknown) => !/^(off|false|0|no|disable)$/i.test(String(v ?? 'on'))
const set = (patch: Record<string, unknown>) => invoke('settings_update', { patch })
const text = (v: unknown) => String(v ?? '').trim()

/** One action, ready to run; null when the value makes no sense (or the PC can't do it). */
export function make(id: string, value: unknown, s: Settings): Act | null {
  const a = (label: string, done: string, run: () => Promise<unknown>, confirm = false): Act => ({ id, label, done, run, confirm })
  const step = async (d: number) => { const v = (await invoke<{ volume: number }>('audio_state')).volume; return invoke('audio_set_volume', { volume: Math.max(0, Math.min(100, v + d)) }) }
  const on = isOn(value), v = pct(value), t = text(value)
  switch (id) {
    case 'volume': return v === null ? null : a(`Set volume to ${v}%`, `Volume is at ${v}%`, () => invoke('audio_set_volume', { volume: v }))
    case 'volume_up': return a('Turn the volume up', 'Volume turned up', () => step(10))
    case 'volume_down': return a('Turn the volume down', 'Volume turned down', () => step(-10))
    case 'mute': return a(on ? 'Mute the sound' : 'Unmute the sound', on ? 'Sound muted' : 'Sound on', () => invoke('audio_set_mute', { muted: on }))
    case 'mic_mute': return a(on ? 'Mute the microphone' : 'Unmute the microphone', on ? 'Microphone muted' : 'Microphone on', () => invoke('mic_set_muted', { muted: on }))
    case 'brightness': return v === null ? null : a(`Set brightness to ${v}%`, `Brightness is at ${v}%`, () => invoke('brightness_set', { value: v }))
    case 'dark_mode': return a(on ? 'Switch to dark mode' : 'Switch to light mode', on ? 'Dark mode on' : 'Light mode on', () => invoke('theme_set_light', { light: !on }))
    case 'do_not_disturb': return a(`Turn Do Not Disturb ${on ? 'on' : 'off'}`, `Do Not Disturb is ${on ? 'on' : 'off'}`, () => toggle('dnd', on))
    case 'wifi': return a(`Turn Wi-Fi ${on ? 'on' : 'off'}`, `Wi-Fi is ${on ? 'on' : 'off'}`, () => toggle('wifi', on))
    case 'bluetooth': return a(`Turn Bluetooth ${on ? 'on' : 'off'}`, `Bluetooth is ${on ? 'on' : 'off'}`, () => toggle('bluetooth', on))
    case 'keep_awake': return a(on ? 'Keep the PC awake' : 'Let the PC sleep again', on ? 'The PC stays awake' : 'The PC may sleep again', () => toggle('keep-awake', on))
    case 'media': {
      const k = t.replace('previous', 'prev')
      const l: Record<string, [string, string]> = { play: ['Play', 'Playing'], pause: ['Pause', 'Paused'], next: ['Next track', 'Skipped'], prev: ['Previous track', 'Went back'] }
      return l[k] ? a(l[k][0], l[k][1], () => invoke('media_control', { action: k })) : null
    }
    case 'show_desktop': return a('Show the desktop', 'Here is your desktop', () => invoke('sys_action', { action: 'show-desktop' }))
    case 'screenshot': return a('Take a screenshot of an area', '', () => ipc.overlayOpen('capture:image'))
    case 'lock': return a('Lock the PC', 'Locked', () => ipc.power('lock'))
    case 'sleep': return a('Put the PC to sleep', '', () => ipc.power('sleep'), true)
    case 'restart_pc': return a('Restart the PC', '', () => ipc.power('restart'), true)
    case 'shut_down': return a('Shut down the PC', '', () => ipc.power('shutdown'), true)
    case 'sign_out': return a('Sign out of Windows', '', () => ipc.power('signout'), true)
    case 'empty_bin': return a('Empty the Recycle Bin', 'Recycle Bin emptied', () => invoke('recycle_bin_empty'), true)
    case 'restart_strata': return a('Restart Strata', '', () => invoke('restart'))
    case 'dock_position': return t === 'top' || t === 'bottom' ? a(`Move the dock to the ${t}`, `The dock is at the ${t}`, () => set({ edge: t })) : null
    case 'dock_size': {
      const n = t === 'bigger' ? s.dockHeight + 8 : t === 'smaller' ? s.dockHeight - 8 : t ? Number(t) : NaN
      if (!Number.isFinite(n)) return null
      const h = Math.round(Math.max(24, Math.min(120, n)))
      return a(t === 'bigger' || t === 'smaller' ? `Make the dock ${t}` : `Set the dock to ${h} px`, `The dock is ${h} px high`, () => set({ dockHeight: h }))
    }
    case 'add_todo': {
      const m = /\s+(?:at\s+|@\s*)?([01]?\d|2[0-3])[:.]([0-5]\d)$/i.exec(t)
      const time = m ? `${m[1].padStart(2, '0')}:${m[2]}` : '', what = m ? t.slice(0, m.index).trim() : t
      if (!what) return null
      return a(`Add to-do: ${what}${time ? ` (${time})` : ''}`, `To-do added: ${what}${time ? `, ${time}` : ''}`, async () => {
        const f = (await ipc.dataRead<{ todos: Todo[] }>('todos')) ?? { todos: [] }
        return ipc.dataWrite('todos', { ...f, todos: [...f.todos, { id: 't' + Date.now(), text: what, done: false, ...(time ? { time } : {}) }] })
      })
    }
    case 'add_note':
      if (!t) return null
      return a(`Save a note: ${t}`, 'Note saved', async () => {
        const f = (await ipc.dataRead<NotesFile>('notes')) ?? { notes: [] as Note[] }
        return ipc.dataWrite('notes', { ...f, notes: [{ id: 'n' + Date.now(), title: t.split('\n')[0].slice(0, 60), text: t, updated: Date.now() }, ...f.notes] })
      })
    case 'timer': {
      const min = Number(value), item = s.items.find((i) => i.widget === 'timer')
      if (!(min > 0 && min <= 1440) || !item) return null
      const ms = min * 60_000, name = min < 1 ? `${Math.round(min * 60)} second` : `${+min.toFixed(1)} minute`
      return a(`Start a ${name} timer`, `A ${name} timer is running`, async () => localStorage.setItem('st:timer:' + item.uid, JSON.stringify({ duration: ms, endsAt: Date.now() + ms, remaining: ms })))
    }
  }
  return null
}

const RULES: [RegExp, string, (m: RegExpExecArray) => unknown][] = [
  [/^(?:set )?(?:the )?(?:volume|sound)(?: to)? (\d{1,3})\s*%?$/, 'volume', (m) => m[1]],
  [/^(?:volume|sound) up$|^turn (?:it|the volume) up$|^louder$/, 'volume_up', () => 0],
  [/^(?:volume|sound) down$|^turn (?:it|the volume) down$|^quieter$/, 'volume_down', () => 0],
  [/^mute$/, 'mute', () => 'on'],
  [/^unmute$/, 'mute', () => 'off'],
  [/^(un)?mute (?:my |the )?(?:mic|microphone)$/, 'mic_mute', (m) => (m[1] ? 'off' : 'on')],
  [/^(?:set )?(?:the )?brightness(?: to)? (\d{1,3})\s*%?$/, 'brightness', (m) => m[1]],
  [/^(dark|light)(?: mode| theme)$/, 'dark_mode', (m) => (m[1] === 'dark' ? 'on' : 'off')],
  [/^(?:do not disturb|dnd)(?: (on|off))?$/, 'do_not_disturb', (m) => m[1] ?? 'on'],
  [/^(?:turn )?wi-?fi (on|off)$|^turn (on|off) wi-?fi$/, 'wifi', (m) => m[1] ?? m[2]],
  [/^(?:turn )?bluetooth (on|off)$|^turn (on|off) bluetooth$/, 'bluetooth', (m) => m[1] ?? m[2]],
  [/^keep (?:the )?(?:pc )?awake(?: (on|off))?$/, 'keep_awake', (m) => m[1] ?? 'on'],
  [/^(play|pause|next|previous|prev)(?: (?:track|song|music))?$/, 'media', (m) => m[1]],
  [/^stop (?:the )?music$/, 'media', () => 'pause'],
  [/^show (?:the )?desktop$/, 'show_desktop', () => 0],
  [/^(?:take a )?screenshot$/, 'screenshot', () => 0],
  [/^lock(?: (?:the )?pc)?$/, 'lock', () => 0],
  [/^sleep$/, 'sleep', () => 0],
  [/^(?:restart|reboot)(?: (?:the )?(?:pc|computer))?$/, 'restart_pc', () => 0],
  [/^shut ?down(?: (?:the )?(?:pc|computer))?$/, 'shut_down', () => 0],
  [/^(?:sign|log) ?out$/, 'sign_out', () => 0],
  [/^empty (?:the )?(?:recycle )?bin$/, 'empty_bin', () => 0],
  [/^(?:restart|reload) (?:strata|(?:the )?dock)$/, 'restart_strata', () => 0],
  [/^(?:move )?(?:the )?dock (?:to )?(?:the )?(top|bottom)$/, 'dock_position', (m) => m[1]],
  [/^(?:make )?(?:the )?dock (bigger|smaller|larger)$/, 'dock_size', (m) => (m[1] === 'larger' ? 'bigger' : m[1])],
]

/** Commands recognised as typed. */
export function typed(q: string, s: Settings): Act[] {
  const t = q.trim(), l = t.toLowerCase().replace(/\s+/g, ' ').replace(/[.!]$/, '')
  const out: (Act | null)[] = []
  for (const [re, id, val] of RULES) { const m = re.exec(l); if (m) out.push(make(id, val(m), s)) }
  const todo = /^(?:(?:add )?(?:a )?(?:to-?do|task)[: ]+|remind me to )(.+)$/i.exec(t)
  if (todo) out.push(make('add_todo', todo[1], s))
  const note = /^(?:(?:add|save) )?(?:a )?note[: ]+(.+)$/i.exec(t)
  if (note) out.push(make('add_note', note[1], s))
  const tm = /^(?:(?:set|start) )?(?:a )?timer(?: for)? (\d+(?:[.,]\d+)?)\s*(m|min|mins|minutes?|h|hours?|s|secs?|seconds?)?$/i.exec(t)
    ?? /^(?:(?:set|start) )?(?:a )?(\d+(?:[.,]\d+)?)[ -]?(min|mins|minutes?|hours?|seconds?) timer$/i.exec(t)
  if (tm) { const n = +tm[1].replace(',', '.'), u = (tm[2] ?? 'm')[0].toLowerCase(); out.push(make('timer', u === 'h' ? n * 60 : u === 's' ? n / 60 : n, s)) }
  return out.filter((x): x is Act => !!x)
}

/** Instructions for the local model. It answers in words, or names actions on one line "DO: […]". */
export const prompt = (widgets: string) => `You are the assistant in Strata, a dock on the user's Windows PC. It is ${new Date().toLocaleString('en-GB', { weekday: 'long', day: 'numeric', month: 'long', year: 'numeric', hour: '2-digit', minute: '2-digit' })}.
Answer in the user's language, briefly, in plain text without Markdown. If you don't know something current (news, prices), say so.
Only when the user wants something done on the PC, reply with exactly one line and nothing else:
DO: [{"action":"<name>","value":<value>}]
Actions: volume (0-100), volume_up, volume_down, mute ("on"/"off"), mic_mute ("on"/"off"), brightness (0-100), dark_mode ("on"/"off"), do_not_disturb ("on"/"off"), wifi ("on"/"off"), bluetooth ("on"/"off"), keep_awake ("on"/"off"), media ("play"/"pause"/"next"/"previous"), show_desktop, screenshot, lock, sleep, restart_pc, shut_down, sign_out, empty_bin, restart_strata, dock_position ("top"/"bottom"), dock_size ("bigger"/"smaller"/pixels 24-120), add_todo ("text 16:00"), add_note ("text"), timer (minutes), open_app ("app name"), web_search ("words"), add_widget (one of: ${widgets}).
Use several objects for several actions. Never invent other actions: say you can't do it instead.`

const DO = /^\s*(?:```\w*\s*)?DO:/
/** The text so far could still turn out to be actions: don't show it as an answer. */
export const maybeCalls = (t: string) => DO.test(t) || /^\s*(?:`{0,3}\w{0,4}\s*)?D?O?:?\s*$/.test(t)

/** The actions in a reply, or null when it is an answer in words. */
export function calls(reply: string): AiCall[] | null {
  if (!DO.test(reply)) return null
  const m = /(\[[\s\S]*\]|\{[\s\S]*\})/.exec(reply)
  try { const v = JSON.parse(m![1]); return (Array.isArray(v) ? v : [v]).filter((x) => x && typeof x.action === 'string').slice(0, 6) } catch { return [] }
}
