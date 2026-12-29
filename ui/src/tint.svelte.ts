// The page takes the colors of the cover while something plays.
import { pc } from './link.svelte'
import { theme } from './theme.svelte'

/** To call while a component starts. */
export function tint(wanted: () => boolean) {
  const from = $derived(wanted() && pc.media?.playing && pc.media.accent ? pc.media : null)
  $effect(() => {
    const root = document.documentElement
    root.classList.toggle('tint', !!from)
    // They come back above a theme that changes.
    void theme.colors
    if (!from) return
    // They are bright: on a light page they couldn't be read.
    const of = (color: string) => (theme.light ? `color-mix(in oklab, ${color} 58%, #000)` : color)
    root.style.setProperty('--gold', of(from.accent!))
    root.style.setProperty('--glow', of(from.second ?? from.accent!))
    root.style.setProperty('--ink', theme.light ? '#ffffff' : '#1b1508')
    return () => ['gold', 'glow', 'ink'].forEach((name) => (theme.colors[name] ? root.style.setProperty(`--${name}`, theme.colors[name]) : root.style.removeProperty(`--${name}`)))
  })
}
