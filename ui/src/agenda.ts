// The appointments of the connected calendars, by day.
import { locale, tr } from './tr.ts'

export interface Event {
  /** Milliseconds since 1970. */
  start: number
  end: number
  /** All day long. */
  day?: boolean
  title: string
  place?: string
  notes?: string
  calendar: string
  color: string
}

const next = (day: Date, by = 1) => new Date(day.getFullYear(), day.getMonth(), day.getDate() + by)

/** Those of a day, also if they began before it. */
export function onDay(events: Event[], day: Date): Event[] {
  const [from, to] = [next(day, 0).getTime(), next(day).getTime()]
  return events.filter((e) => e.start < to && (e.end > from || e.start >= from))
}

/** Not over yet. */
export const coming = (events: Event[], now: number) => events.filter((e) => e.end > now || e.start >= now)

/** The colors of each day of a month, at most three. */
export function marks(events: Event[], first: Date, count: number): string[][] {
  const last = next(first, count).getTime()
  const inside = events.filter((e) => e.start < last && e.end >= first.getTime())
  return Array.from({ length: count }, (_, i) => [...new Set(onDay(inside, next(first, i)).map((e) => e.color))].slice(0, 3))
}

const hour = (at: number) => new Date(at).toLocaleTimeString(locale, { hour: '2-digit', minute: '2-digit' })

/** `09:30–10:30`, seen from one of its days. */
export function hours(e: Event, day: Date): string {
  if (e.day) return tr('All day')
  const [from, to] = [next(day, 0).getTime(), next(day).getTime()]
  if (e.start < from) return e.end >= to ? tr('All day') : tr('until {0}', hour(e.end))
  if (e.end > to) return tr('from {0}', hour(e.start))
  return e.end > e.start ? `${hour(e.start)}–${hour(e.end)}` : hour(e.start)
}

/** The whole of it: `Fri 25 Dec, 09:30–10:30`, `Sat 26 Dec – Tue 29 Dec` */
export function when(e: Event): string {
  const date = (at: number) => new Date(at).toLocaleDateString(locale, { weekday: 'short', day: 'numeric', month: 'short' })
  // An appointment of the whole day ends at the midnight after it.
  const [from, to] = [date(e.start), date(Math.max(e.start, e.end - 1))]
  if (e.day) return from === to ? `${from}, ${tr('All day')}` : `${from} – ${to}`
  if (from === to) return `${from}, ${e.end > e.start ? `${hour(e.start)}–${hour(e.end)}` : hour(e.start)}`
  return `${from}, ${hour(e.start)} – ${date(e.end)}, ${hour(e.end)}`
}

/** `Today`, `Tomorrow`, `Fri 25 Dec` */
export function dayName(at: Date, today: Date): string {
  const same = (d: Date) => d.toDateString() === at.toDateString()
  if (same(today)) return tr('Today')
  if (same(next(today))) return tr('Tomorrow')
  return at.toLocaleDateString(locale, { weekday: 'short', day: 'numeric', month: 'short' })
}
