// The light Markdown of the answers of an AI, in pieces to draw: it never becomes HTML.

/** Written as a question, or as something to do for whoever answers. Other words go to the web as always. */
export const isQuestion = (text: string) => /\S\s.*\?$/.test(text) || /^(why|how|what|what's|who|when|where|which|explain|translate|summari[sz]e|write|perch[eéè]|come|cosa|cos'è|che cos|chi|quando|dove|quant[oaie]|qual[ei]?|spiega(mi)?|traduci(mi)?|riassumi(mi)?|scrivi(mi)?|dimmi)\s+\S+\s+\S/i.test(text)

export interface Piece { text: string; kind?: 'b' | 'code' }
interface Text { kind: 'p' | 'h'; pieces: Piece[] }
interface List { kind: 'ul' | 'ol'; from: number; items: { pieces: Piece[]; deep: boolean }[] }
export type Block = Text | { kind: 'code'; text: string } | List

export function pieces(line: string): Piece[] {
  const all: Piece[] = []
  let at = 0
  for (const found of line.matchAll(/`([^`]+)`|\*\*(\S(?:.*?\S)?)\*\*|\[([^\]]+)\]\((https?:[^\s)]+)\)/g)) {
    if (found.index > at) all.push({ text: line.slice(at, found.index) })
    if (found[1]) all.push({ text: found[1], kind: 'code' })
    else if (found[2]) all.push({ text: found[2], kind: 'b' })
    // The address must be seen.
    else all.push({ text: found[3] === found[4] ? found[4] : `${found[3]} (${found[4]})` })
    at = found.index + found[0].length
  }
  if (at < line.length) all.push({ text: line.slice(at) })
  return all
}

/** Also while it's being written: what is still open goes to the end. */
export function blocks(text: string): Block[] {
  const all: Block[] = []
  let code: string[] | null = null
  let gap = true
  for (const line of text.split(/\r?\n/)) {
    if (/^\s*```/.test(line)) {
      if (code) all.push({ kind: 'code', text: code.join('\n') })
      code = code ? null : []
      gap = true
      continue
    }
    if (code) {
      code.push(line)
      continue
    }
    if (!line.trim()) {
      gap = true
      continue
    }
    const last = all.at(-1)
    const item = /^(\s*)(?:[-*+]|(\d+)[.)])\s+(.*)$/.exec(line)
    const title = /^#{1,6}\s+(.*)$/.exec(line)
    if (item) {
      const kind = item[2] ? 'ol' : 'ul'
      const one = { pieces: pieces(item[3]), deep: item[1].length > 1 }
      // A list inside another one goes on with it.
      if (last && (last.kind === kind || (one.deep && (last.kind === 'ul' || last.kind === 'ol')))) (last as List).items.push(one)
      else all.push({ kind, from: Number(item[2] ?? 1), items: [one] })
    } else if (title) all.push({ kind: 'h', pieces: pieces(title[1]) })
    else if (!gap && last?.kind === 'p') last.pieces.push({ text: '\n' }, ...pieces(line))
    else all.push({ kind: 'p', pieces: pieces(line.trim()) })
    gap = false
  }
  if (code) all.push({ kind: 'code', text: code.join('\n') })
  return all
}
