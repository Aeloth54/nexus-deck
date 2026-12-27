// The key of the AI: a question said to the phone, or written, and the answer from the PC.
import { phoneApp, send, talking } from './link.svelte'
import { dictation, hear as dictated } from './dictate.svelte'
import { guess } from './tongue'
import { tr } from './tr'

export const voice = $state({
  open: false,
  /** The phone is listening, and what it understood so far. */
  hearing: false,
  heard: '',
  /** The language it expects. */
  tongue: '',
  turns: [] as { mine: boolean; text: string }[],
  busy: false,
  doing: null as 'web' | 'pc' | null,
  why: '',
})
/** Only the app can listen: a browser can't on a page of the home network. */
export const listens = !!phoneApp?.listen

let n = 0
/** The PC remembers the conversation only as long as the connection. */
let fresh = true

/** `tongue`: the language chosen for the key, if any. */
export function openVoice(tongue?: string) {
  Object.assign(voice, { open: true, tongue: tongue || guess(navigator.language, document.documentElement.lang), turns: [], heard: '', why: '' })
  fresh = true
  if (listens) listen()
}

export function closeVoice() {
  if (voice.hearing) phoneApp?.hush?.(false)
  stop()
  voice.open = voice.hearing = false
}

export function listen() {
  stop()
  Object.assign(voice, { hearing: true, heard: '', why: '' })
  phoneApp?.listen?.(voice.tongue)
}
/** What was said so far is the question. */
export const enough = () => phoneApp?.hush?.(true)

export function question(text: string) {
  text = text.trim().slice(0, 1000)
  if (!text) return
  if (voice.hearing) phoneApp?.hush?.(false)
  Object.assign(voice, { hearing: false, heard: '', why: '' })
  if (!send({ t: 'ask', n: ++n, text, fresh })) {
    voice.why = tr('PC not connected')
    return
  }
  if (fresh) voice.turns = []
  fresh = false
  // The one before had no answer: the PC forgets it too.
  if (voice.turns.at(-1)?.mine) voice.turns.pop()
  voice.turns.push({ mine: true, text })
  voice.busy = true
}

/** What had arrived stays. */
export function stop() {
  if (!voice.busy) return
  send({ t: 'hush' })
  n++
  voice.busy = false
  voice.doing = null
}

talking.reply = (which, piece) => {
  if (which !== n || !voice.busy) return
  if (piece.doing) voice.doing = piece.doing
  if (piece.text) {
    voice.doing = null
    if (voice.turns.at(-1)!.mine) voice.turns.push({ mine: false, text: '' })
    voice.turns.at(-1)!.text += piece.text
  }
  if (piece.error) voice.why = piece.error
  if (piece.error || piece.done) {
    voice.busy = false
    voice.doing = null
  }
}
talking.lost = () => {
  fresh = true
  if (voice.busy) voice.why = tr('Nexus is not responding')
  voice.busy = false
  voice.doing = null
}

const troubles: Record<string, string> = {
  permission: tr('Nexus can’t use the microphone. Allow it in the Android settings, among the permissions of the Nexus app.'),
  missing: tr('This phone has no speech service: write the question.'),
  language: tr('The speech service of the phone doesn’t know this language: write the question.'),
  nothing: tr('Nothing was heard. Tap the microphone and try again.'),
  network: tr('The speech service of the phone is not responding. Check its internet connection.'),
}
/** What the app understands (`android/`, `Ear.kt`). */
function hear(now: { ready?: boolean; text?: string; piece?: boolean; done?: boolean; error?: string }) {
  if (dictation.open) return dictated(now)
  if (!voice.hearing) return
  if (now.text) voice.heard = now.text
  if (now.done) return question(voice.heard)
  if (!now.error) return
  voice.hearing = false
  voice.why = troubles[now.error] ?? tr('Listening failed. Tap the microphone and try again.')
}
Object.assign(window, { nexusHeard: hear })
