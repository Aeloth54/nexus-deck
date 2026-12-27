// The AIs that answer the questions of the search.
import { tr } from '../tr'
import { api } from '../studio/store.svelte'

export type Id = 'claude' | 'codex' | 'antigravity' | 'ollama'
export interface Mind { id: Id; name: string; ready: boolean; tools: boolean; models: [string, string][] }
export interface Minds { chosen: { favorite: Id | null; claude: string | null; ollama: string | null }; key: boolean; list: Mind[] }
/** `show`: what is seen of a question that has a whole text inside. */
export interface Turn { mine: boolean; text: string; show?: string }
/** `about`: it's about a selected text. `over`: the answer can take its place. */
export interface Talk { mind: Id; name: string; turns: Turn[]; busy: boolean; doing: 'web' | 'pc' | null; why: string; when: number; about?: boolean; over?: boolean; picture?: string }

/** The last one, for who comes back to it soon. */
const kept = $state<{ talk: Talk | null }>({ talk: null })
export const lately = () => (kept.talk && Date.now() - kept.talk.when < 15 * 60_000 ? kept.talk : null)

let minds: Minds | null = null
/** What was known the last time, at once, and then as it is now. */
export function readMinds(tell: (now: Minds) => void) {
  if (minds) tell(minds)
  api<Minds>('ask').then((now) => tell((minds = now)), () => {})
}
/** On a row: Ollama has the name of its model. */
export function nameOf(mind: Mind, all: Minds) {
  if (mind.id !== 'ollama') return mind.name
  return (mind.models.find(([id]) => id === all.chosen.ollama) ?? mind.models[0])?.[1] ?? mind.name
}
/** The favorite first, then the others that can answer. None without a favorite. */
export const asked = (all: Minds | null) => (all?.chosen.favorite ? [...all.list].sort((a, b) => +(b.id === all.chosen.favorite) - +(a.id === all.chosen.favorite)).filter((m) => m.ready) : [])

/** Those that can look at a picture. */
export const seers = (all: Minds | null) => asked(all).filter((m) => m.id !== 'antigravity')

export function start(mind: Id, name: string): Talk {
  kept.talk = { mind, name, turns: [], busy: false, doing: null, why: '', when: Date.now() }
  return kept.talk
}

/** Sends the question. The answer stops with `signal`: what had arrived stays. */
export async function ask(talk: Talk, question: string, signal: AbortSignal, show?: string) {
  talk.why = ''
  // After an error the same question can be asked again.
  if (talk.turns.at(-1)?.mine) talk.turns.pop()
  talk.turns.push({ mine: true, text: question, show })
  talk.busy = true
  try {
    const answer = await fetch('/api/ask', {
      method: 'POST', signal, headers: { 'content-type': 'application/json' },
      body: JSON.stringify({ who: talk.mind, about: !!talk.about, picture: talk.picture, turns: talk.turns.map(({ mine, text }) => ({ mine, text })) }),
    })
    if (!answer.ok || !answer.body) throw new Error(tr('Nexus is not responding'))
    const reader = answer.body.pipeThrough(new TextDecoderStream()).getReader()
    let left = ''
    let done = false
    for (;;) {
      const { value, done: end } = await reader.read()
      if (end) break
      const lines = (left + value).split('\n')
      left = lines.pop()!
      for (const line of lines) {
        const said = JSON.parse(line) as { text?: string; doing?: Talk['doing']; error?: string; done?: boolean }
        if (said.error) throw new Error(said.error)
        if (said.done) done = true
        if (said.doing) talk.doing = said.doing
        if (!said.text) continue
        talk.doing = null
        if (talk.turns.at(-1)!.mine) talk.turns.push({ mine: false, text: '' })
        talk.turns.at(-1)!.text += said.text
      }
    }
    if (!done) throw new Error(tr('Nexus is not responding'))
  } catch (e) {
    if (!signal.aborted) talk.why = (e as Error).message
  }
  talk.busy = false
  talk.doing = null
  talk.when = Date.now()
}

/** The same talk in the app of the AI, on the web: the last question, or all of it if it's longer. */
export function elsewhere(talk: Talk): { url: string; copy: string } | null {
  const sites = { claude: 'https://claude.ai/new?q=', codex: 'https://chatgpt.com/?q=', antigravity: 'https://gemini.google.com/app', ollama: '' }
  const site = sites[talk.mind]
  // A picture can't go with it.
  if (!site || talk.picture) return null
  const all = talk.turns.length > 2 ? talk.turns.map((t) => `${t.mine ? tr('Me') : talk.name}: ${t.text}`).join('\n\n') : talk.turns[0].text
  const query = encodeURIComponent(all)
  return { copy: all, url: !site.endsWith('=') ? site : query.length < 6000 ? site + query : site.slice(0, site.indexOf('?')) }
}
