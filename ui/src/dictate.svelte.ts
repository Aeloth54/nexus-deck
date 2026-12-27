// The key to dictate: while it's held the PC listens, or the phone, and the PC writes where the
// cursor is.
import { dictating, phoneApp, send, toast } from './link.svelte'
import { guess } from './tongue'
import { tr } from './tr'

export const dictation = $state({
  /** The finger is on the key. */
  held: false,
  /** The last words may still have to arrive. */
  open: false,
  /** The microphone is open. */
  ready: false,
  /** What was understood and not yet written, and what was. */
  heard: '',
  written: '',
  tongue: '',
  byPhone: false,
})

let late = 0
let n = 0

/** Only from the phone: the PC writes by itself what it hears. */
function piece(text = dictation.heard) {
  dictation.heard = ''
  text = text.trim()
  if (!text) return
  if (dictation.byPhone && !send({ t: 'write', text })) return
  dictation.written = `${dictation.written} ${text}`.slice(-300)
}

function close() {
  clearTimeout(late)
  // Whatever the phone understood gets written, even if listening failed.
  if (dictation.byPhone) piece()
  dictation.open = dictation.held = false
}

/** `tongue`: the language chosen for the key, if any. */
export function dictate(tongue?: string, byPhone = false) {
  if (byPhone && !phoneApp) return toast(tr('To dictate you need the Nexus app on the phone'))
  if (byPhone && !phoneApp!.dictate) return toast(tr('To dictate, update the Nexus app on the phone'))
  if (dictation.open) close()
  tongue ||= guess(navigator.language, document.documentElement.lang)
  if (!byPhone && !send({ t: 'hear', n: ++n, tongue })) return
  Object.assign(dictation, { held: true, open: true, ready: false, heard: '', written: '', tongue, byPhone })
  navigator.vibrate?.(30)
  if (byPhone) phoneApp!.dictate!(tongue)
}

export function lift() {
  if (!dictation.held) return
  dictation.held = false
  if (dictation.byPhone) phoneApp?.hush?.(true)
  else send({ t: 'lift' })
  late = window.setTimeout(() => {
    if (dictation.byPhone) phoneApp?.hush?.(false)
    close()
  }, 7000)
}

const troubles: Record<string, string> = {
  short: tr('Hold the key while you speak'),
  nothing: tr('Nothing was heard'),
  allow: tr('Allow the microphone, then hold the key again'),
  permission: tr('Allow the microphone, then hold the key again'),
  missing: tr('This phone has no speech service'),
  language: tr('The speech service of the phone doesn’t know this language'),
  network: tr('The speech service of the phone is not responding'),
}
interface Heard {
  ready?: boolean
  text?: string
  piece?: boolean
  done?: boolean
  error?: string
  /** What went wrong on the PC, in words. */
  why?: string
}
/** What the app understands (`android/`, `Ear.kt`), or the PC. */
export function hear(now: Heard) {
  if (now.ready) dictation.ready = true
  if (now.text) dictation.heard = now.text
  if (now.piece) piece()
  if (!now.done && !now.error && !now.why) return
  close()
  if (now.why) toast(now.why)
  else if (now.error && !(now.error === 'nothing' && dictation.written)) toast(troubles[now.error] ?? tr('Listening failed'))
}
dictating.heard = (which, now) => {
  if (dictation.open && !dictation.byPhone && which === n) hear(now as Heard)
}
dictating.lost = () => {
  if (dictation.open && !dictation.byPhone) close()
}
