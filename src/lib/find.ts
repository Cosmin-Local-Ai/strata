// Finding things by name, shared by Start Search and Ask: how well a name matches what was typed, and
// which files are yours rather than Windows' or a program's.
import { invoke } from '@tauri-apps/api/core'

/** 0 = no match; higher = better (whole start > word start > anywhere, then initials, then keywords). */
export function score(q: string, name: string, extra = ''): number {
  const n = name.toLowerCase(), t = q.trim().toLowerCase()
  if (!t) return 0
  if (n === t) return 100
  if (n.startsWith(t)) return 90 - Math.min(20, n.length - t.length) / 4
  if (n.split(/[\s\-_.]+/).some((w) => w.startsWith(t))) return 70
  const initials = n.split(/[\s\-_.]+/).map((w) => w[0]).join('')
  if (t.length >= 2 && initials.startsWith(t)) return 60
  if (n.includes(t)) return 50
  // Keywords match at word starts only ("word" must not find "password").
  if (extra && t.split(/\s+/).every((w) => extra.split(' ').some((k) => k.startsWith(w)))) return 30
  return 0
}

// Folders that hold Windows', programs' or tools' files rather than yours.
const SKIP_ROOT = new Set(['windows', 'program files', 'program files (x86)', 'programdata', 'system volume information', '$recycle.bin', 'recovery', 'msocache'])
const SKIP_ANY = new Set(['appdata', 'node_modules', '.git', '.cache', 'target', '.venv', '__pycache__'])
const GAMES = new Set(['steam', 'steamlibrary', 'steamapps', 'epic games', 'riot games', 'windowsapps', 'xboxgames', 'games', 'ruby34-x64', 'python', 'msys64', 'cygwin64'])

/** Like Windows Search: inside your user folder anything but AppData and hidden folders; on other drives
 *  anything outside program, game and tool folders. Not a real path: not yours. */
export function isYours(path: string, home: string): boolean {
  const l = path.toLowerCase()
  if (!/^[a-z]:[\\/]/.test(l)) return false
  const parts = l.split(/[\\/]/)
  if (parts.slice(1, -1).some((x) => SKIP_ANY.has(x) || x.startsWith('.'))) return false
  if (home && l.startsWith(home + '\\')) return true
  if (SKIP_ROOT.has(parts[1] ?? '') || GAMES.has(parts[1] ?? '')) return false
  // Elsewhere on the system drive (e.g. C:\Tools): only if the first folder isn't a program's.
  return !(l.startsWith(home.slice(0, 2)) && parts.length > 2 && !/^(dev|projects|work|documents|data)$/.test(parts[1]))
}

/** Names match at word starts, like Windows Search ("word" finds "Word report", not "password"). */
export function nameFits(q: string, name: string): boolean {
  const tk = name.replace(/([a-z])([A-Z])/g, '$1 $2').toLowerCase().split(/[^\p{L}\p{N}]+/u).filter(Boolean)
  return q.toLowerCase().split(/\s+/).filter(Boolean).every((w) => tk.some((x) => x.startsWith(w)))
}

export type FileHit = { path: string; name: string; folder: boolean }
let home: Promise<string> | undefined, everything: Promise<boolean> | undefined
/** Your files and folders by name: Everything when it runs, else your main folders and recent items. */
export async function findFiles(q: string, max = 8): Promise<FileHit[]> {
  const t = q.trim()
  if (t.length < 2) return []
  home ??= invoke<string>('folder_path', { which: 'downloads' }).then((d) => d.replace(/[\\/][^\\/]+$/, '').toLowerCase()).catch(() => '')
  everything ??= invoke<boolean>('everything_running').catch(() => false)
  const [h, ev] = await Promise.all([home, everything])
  const r = ev ? await invoke<FileHit[]>('everything_search', { query: t, max: 60 }) : await invoke<FileHit[]>('quick_files', { query: t, max })
  return r.filter((f) => isYours(f.path, h) && nameFits(t, f.name)).slice(0, max)
}
