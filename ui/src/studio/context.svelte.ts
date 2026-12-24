// The right-click menu: a single one for the whole Studio.
import { tr } from '../tr'

export interface Entry {
  icon: string
  name: string
  /** The shortcut that does the same thing. */
  keys?: string
  bad?: boolean
  off?: boolean
  run: () => void
}

export const menu = $state({ x: 0, y: 0, items: null as (Entry | null)[] | null })

/** `null` among the entries is a separator. */
export function openMenu(e: MouseEvent, items: (Entry | null)[]) {
  e.preventDefault()
  e.stopPropagation()
  menu.x = e.clientX
  menu.y = e.clientY
  menu.items = items
}

type Field = HTMLInputElement | HTMLTextAreaElement

export function writable(target: EventTarget | null): Field | null {
  const field = (target as Element | null)?.closest?.('input, textarea') as Field | null
  return field && !['checkbox', 'color', 'range'].includes(field.type) ? field : null
}

export function fieldMenu(e: MouseEvent, field: Field) {
  // In number fields the selection can't be read.
  const chosen = field.selectionStart === null || field.selectionStart !== field.selectionEnd
  const secret = field.type === 'password'
  const locked = field.readOnly || field.disabled
  const edit = (command: string) => () => {
    field.focus()
    document.execCommand(command)
  }
  openMenu(e, [
    { icon: 'fa-solid fa-scissors', name: tr('Cut'), keys: 'Ctrl+X', off: !chosen || secret || locked, run: edit('cut') },
    { icon: 'fa-solid fa-copy', name: tr('Copy'), keys: 'Ctrl+C', off: !chosen || secret, run: edit('copy') },
    {
      icon: 'fa-solid fa-paste', name: tr('Paste'), keys: 'Ctrl+V', off: locked,
      run: async () => {
        const text = await navigator.clipboard.readText().catch(() => '')
        field.focus()
        // This way it counts as typed by hand: saved and undone the same way.
        if (text) document.execCommand('insertText', false, text)
      },
    },
    null,
    { icon: 'fa-solid fa-text-width', name: tr('Select all'), keys: 'Ctrl+A', off: !field.value, run: () => { field.focus(); field.select() } },
  ])
}
