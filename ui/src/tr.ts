// What the user reads. The code holds the English text, `it.json` the Italian.
// A `#` starts a note for the translator, never shown: `tr('Close#window')`.
import italian from './it.json' with { type: 'json' }

/** The server writes the chosen language into the page. */
const language = typeof document === 'undefined' ? 'en' : document.documentElement.lang

/** For dates, times and numbers. */
export const locale = language === 'it' ? 'it-IT' : 'en-GB'

/** With the comma or the point of the language. */
export const decimal = (n: number, digits: number) => (language === 'it' ? n.toFixed(digits).replace('.', ',') : n.toFixed(digits))

const words: Record<string, string> = language === 'it' ? italian : {}

/** `tr('{0} of {1}', 2, 5)` */
export function tr(text: string, ...values: unknown[]): string {
  const said = words[text] ?? text.split('#')[0]
  return values.length ? said.replace(/\{(\d)\}/g, (_, i) => String(values[i])) : said
}
