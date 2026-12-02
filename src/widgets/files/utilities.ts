// Quick Utilities: one click to the Windows tools you reach for most.
import { Activity, Binary, Calculator, Cpu, FileCode, HardDrive, Info, Keyboard, ListTree, NotebookPen, Scissors, Settings2, SquareTerminal, Terminal, TriangleAlert, Wrench } from '@lucide/svelte'

// admin: can run as administrator (right-click). Store apps (Calculator, Snipping Tool) can't.
export const UTILITIES: { label: string; icon: any; target: string; args?: string; admin?: boolean }[] = [
  { label: 'Terminal', icon: SquareTerminal, target: 'wt.exe', admin: true },
  { label: 'PowerShell', icon: Terminal, target: 'powershell.exe', admin: true },
  { label: 'Command Prompt', icon: Binary, target: 'cmd.exe', admin: true },
  { label: 'Snipping Tool', icon: Scissors, target: 'ms-screenclip:' },
  { label: 'Task Manager', icon: Activity, target: 'taskmgr.exe', admin: true },
  { label: 'Calculator', icon: Calculator, target: 'calc.exe' },
  { label: 'Notepad', icon: NotebookPen, target: 'notepad.exe', admin: true },
  { label: 'Control Panel', icon: Settings2, target: 'control.exe', admin: true },
  { label: 'Device Manager', icon: Cpu, target: 'devmgmt.msc', admin: true },
  { label: 'Disk Management', icon: HardDrive, target: 'diskmgmt.msc', admin: true },
  { label: 'Services', icon: ListTree, target: 'services.msc', admin: true },
  { label: 'Registry Editor', icon: FileCode, target: 'regedit.exe', admin: true },
  { label: 'Event Viewer', icon: TriangleAlert, target: 'eventvwr.msc', admin: true },
  { label: 'Resource Monitor', icon: Wrench, target: 'resmon.exe', admin: true },
  { label: 'System Info', icon: Info, target: 'msinfo32.exe', admin: true },
  { label: 'Character Map', icon: Keyboard, target: 'charmap.exe', admin: true },
]
