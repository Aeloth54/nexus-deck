// The page takes the colors of the cover while something plays.
import { pc } from './link.svelte'

/** To call while a component starts. */
export function tint(wanted: () => boolean) {
  const from = $derived(wanted() && pc.media?.playing && pc.media.accent ? pc.media : null)
  $effect(() => {
    const root = document.documentElement
    root.classList.toggle('tint', !!from)
    if (!from) return
    root.style.setProperty('--gold', from.accent)
    root.style.setProperty('--glow', from.second ?? from.accent)
    return () => {
      root.style.removeProperty('--gold')
      root.style.removeProperty('--glow')
    }
  })
}
