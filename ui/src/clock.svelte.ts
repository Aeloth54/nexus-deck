// A single clock for the whole page. Whoever reads only `time` is redrawn once a minute.
import { locale } from './tr'
const hm = (d: Date) => d.toLocaleTimeString(locale, { hour: '2-digit', minute: '2-digit' })

export const clock = $state({ time: hm(new Date()), secs: '', now: Date.now(), day: new Date() })

function tick() {
  const now = new Date()
  clock.now = now.getTime()
  clock.time = hm(now)
  clock.secs = String(now.getSeconds()).padStart(2, '0')
  if (now.toDateString() !== clock.day.toDateString()) clock.day = now
  window.setTimeout(tick, 1005 - now.getMilliseconds())
}
tick()
