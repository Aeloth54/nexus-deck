// A first page for a new deck: things that work at once, without connecting anything.
import { library } from './catalog'
import { commit, grid, studio } from './store.svelte'

const wanted: [string, number, number][] = [
  ['category_volume', 0, 0], ['media', 2, 0], ['audio_output', 5, 0], ['audio_input', 5, 1],
  ['weather', 0, 1], ['timer', 0, 2],
]
/** Only on an empty page, and what fits. */
export function samples() {
  const g = grid()
  if (!g || studio.folder !== null || g.buttons.some((b) => b)) return
  const all = library.flatMap((s) => s.groups.flatMap((group) => group.kinds))
  for (const [id, x, y] of wanted) {
    const make = all.find((k) => k.id === id)?.make
    if (!make) continue
    const { w = 1, h = 1 } = make
    if (x + w > g.cols || y + h > g.rows) continue
    g.buttons.push({ name: '', icon: 'fa-solid fa-circle', elementType: 'button', actionType: '', actionValue: '', showLabel: true, ...structuredClone(make), x, y, w, h })
  }
  commit()
}
