import { pc, type Page } from './link.svelte'

/** Background of the page: color and, on top, the picture already darkened. */
export function backdrop({ background: b }: Page) {
  if (!b) return ''
  const shade = `color-mix(in srgb, var(--bg) ${b.dim}%, transparent)`
  const image = b.image ? `background-image: linear-gradient(${shade}, ${shade}), url("${b.image}${pc.files}");` : ''
  return image + (b.color ? `background-color: ${b.color};` : '')
}
