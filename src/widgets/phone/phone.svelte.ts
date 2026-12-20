import { invoke } from '@tauri-apps/api/core'
import { listen } from '@tauri-apps/api/event'

export type PhoneState = {
  on: boolean; url: string; qr: string; network: string; seen: boolean
  files: { id: string; name: string; size: number }[]
  received: { name: string; path: string; size: number; at: number; text: string | null }[]
}
export const phone = $state<{ value: PhoneState }>({ value: { on: false, url: '', qr: '', network: '', seen: false, files: [], received: [] } })
let started = false
export function usePhone() {
  if (started) return
  started = true
  invoke<PhoneState>('phone_state').then((s) => (phone.value = s))
  listen<PhoneState>('phone:state', (e) => (phone.value = e.payload))
}
export const size = (b: number) => b >= 1e9 ? `${(b / 1e9).toFixed(1)} GB` : b >= 1e6 ? `${(b / 1e6).toFixed(1)} MB` : `${Math.max(1, Math.round(b / 1e3))} KB`
