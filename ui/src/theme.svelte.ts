// The theme the page wears. The PC sends its colors (`crates/nexus-core/src/theme.rs`); the last one
// is kept, so that the page opens already dressed.
import type { Paints } from './widgets/look'

export interface Theme { id: string; light: boolean; colors: Record<string, string>; pane?: string }

const KEPT = 'theme'
const first: Theme = { id: 'nexus', light: false, colors: { bg: '#0a0c10', s1: '#13161c', tx: '#e9ecf1', blue: '#6fb4f8', gold: '#dcb86f' } }
export const theme = $state({ ...first })
let worn: string[] = []
/** The bar and the Studio, in their own windows: there Windows blurs what is behind. */
const ours = '__TAURI_INTERNALS__' in window && /studio|bar/.test(location.pathname)
/** Whether this page is on real glass. */
export const onGlass = () => ours && theme.id === 'glass'

/** Puts it on. */
export function wear(now: Theme) {
  Object.assign(theme, { pane: undefined }, now)
  const { style, classList } = document.documentElement
  worn.forEach((name) => style.removeProperty(name))
  const all = Object.entries(now.colors).map(([name, color]) => [`--${name}`, color])
  if (now.pane) all.push(['--pane', `url("${now.pane}")`])
  all.forEach(([name, value]) => style.setProperty(name, value))
  worn = all.map(([name]) => name)
  classList.toggle('light', now.light)
  classList.toggle('glass', now.id === 'glass')
  classList.toggle('real', onGlass())
  classList.toggle('desk', now.id === 'desk')
  document.querySelector('meta[name="theme-color"]')?.setAttribute('content', now.colors.bg)
}
export function receive(now: Theme) {
  wear(now)
  localStorage.setItem(KEPT, JSON.stringify(now))
}
try {
  const kept = localStorage.getItem(KEPT)
  if (kept) wear(JSON.parse(kept))
} catch {
  localStorage.removeItem(KEPT)
}

const paints = $derived<Paints | undefined>(
  theme.id === 'nexus' && theme.colors.gold === first.colors.gold ? undefined
    : { accent: theme.colors.gold, other: theme.colors.blue, back: theme.id === 'glass' ? theme.colors.bg : theme.colors.s1, color: theme.colors.tx, light: theme.light },
)
/** What the widgets take from the theme, where nothing was chosen. */
export const forWidgets = () => paints
