// The time spent at the PC, a week at a time.
export type Days = Record<string, Record<string, number>>

/** `2026-12-25`, where the PC is. */
export const dayOf = (d: Date) => `${d.getFullYear()}-${String(d.getMonth() + 1).padStart(2, '0')}-${String(d.getDate()).padStart(2, '0')}`

/** The days of a week, from Monday; `back` weeks ago. */
export function week(now: Date, back: number): Date[] {
  const monday = now.getDate() - ((now.getDay() + 6) % 7) - back * 7
  return Array.from({ length: 7 }, (_, i) => new Date(now.getFullYear(), now.getMonth(), monday + i))
}

const sum = (all: number[]) => all.reduce((a, b) => a + b, 0)
export const total = (days: Days, day: string) => sum(Object.values(days[day] ?? {}))

/** How long each app was used on those days, the most used first. */
export function apps(days: Days, which: string[]): [string, number][] {
  const all: Record<string, number> = {}
  for (const day of which) for (const [exe, secs] of Object.entries(days[day] ?? {})) all[exe] = (all[exe] ?? 0) + secs
  return Object.entries(all).filter(([, secs]) => secs >= 60).sort((a, b) => b[1] - a[1])
}

export function long(secs: number): string {
  const minutes = Math.round(secs / 60)
  const [h, m] = [Math.floor(minutes / 60), minutes % 60]
  return h ? (m ? `${h} h ${m} min` : `${h} h`) : `${m} min`
}

/** Where the lines behind the bars go: a round number of hours that has all of them below. */
export const top = (most: number) => [1, 2, 4, 6, 8, 12, 16, 24].find((h) => most <= h * 3600) ?? 24
