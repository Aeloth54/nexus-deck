// Testing a button from the Studio, as if tapping it on the phone.
import { tr } from '../tr'
import { toast } from '../link.svelte'
import { api, go, settled, studio } from './store.svelte'

export type Touch = 'tap' | 'hold' | 'second'
interface Answer { now: 'done' | 'confirm' | 'types' | 'page'; page?: string; text?: string }
const WAIT = 3

export const trial = $state({
  /** The button the rest refers to. */
  key: '',
  touch: 'tap' as Touch,
  now: 'idle' as 'idle' | 'busy' | 'confirm' | 'count',
  left: 0,
  good: true,
  text: '',
})
let timer = 0

export const keyOf = (i: number | null) => `${studio.page}/${studio.folder}/${i}`

export function stop() {
  clearInterval(timer)
  Object.assign(trial, { now: 'idle', text: '' })
}

export async function start(touch: Touch, sure = false, ready = false) {
  const i = studio.selected
  if (i === null) return
  clearInterval(timer)
  const key = keyOf(i)
  Object.assign(trial, { key, touch, now: 'busy', text: '', good: true })
  const end = (good: boolean, text: string) => trial.key === key && Object.assign(trial, { now: 'idle', good, text })
  if (!(await settled())) return end(false, tr('Save the change first.'))
  const at = studio.folder === null ? { i } : { i: studio.folder, sub: i }
  let answer: Answer
  try {
    answer = await api<Answer>('button/test', 'POST', { page: studio.page, ...at, touch, sure, ready })
  } catch (e) {
    return end(false, (e as Error).message)
  }
  if (trial.key !== key) return
  if (answer.now === 'confirm') trial.now = 'confirm'
  else if (answer.now === 'types') wait(key, touch, sure)
  else if (answer.now === 'page') {
    end(true, '')
    if (!studio.config?.pages[answer.page!]) return end(false, tr('Page {0} doesn’t exist.', answer.page))
    go(answer.page!)
    toast(tr('The phone opens this page: {0}', answer.page))
  } else end(true, answer.text ?? tr('Done.'))
}

/** The time to switch to the window that should get the keys. */
function wait(key: string, touch: Touch, sure: boolean) {
  Object.assign(trial, { now: 'count', left: WAIT })
  timer = window.setInterval(() => {
    if (trial.key !== key || keyOf(studio.selected) !== key) return stop()
    if (--trial.left > 0) return
    clearInterval(timer)
    // They would end up inside the Studio.
    if (document.hasFocus()) Object.assign(trial, { now: 'idle', good: false, text: tr('The Studio is still in front: nothing was typed. Try again and switch to the other window right away.') })
    else start(touch, sure, true)
  }, 1000)
}
