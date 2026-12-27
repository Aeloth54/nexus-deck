// What the finger on the touchpad and the keyboard of the phone become. Without the page, so that it
// can be tested.

/** How far the pointer goes for a finger that went this far in this many milliseconds: slow is exact. */
export function gain(far: number, ms: number) {
  const speed = far / Math.max(1, ms)
  return 1.2 + Math.min(2.3, speed * 1.4)
}

/** Whole steps for the PC, and what is left for the next time. */
export function whole(x: number): [number, number] {
  const now = Math.trunc(x)
  return [now, x - now]
}

/** Always first in the field: without it, a backspace in an empty field wouldn't be noticed. */
export const MARK = '\u200b'

/** From what was in the field to what is there now: how many letters to delete, and what to write. */
export function change(old: string, now: string): { back: number; text: string } {
  const lost = !now.startsWith(MARK)
  const [a, b] = [Array.from(old.replaceAll(MARK, '')), Array.from(now.replaceAll(MARK, ''))]
  let same = 0
  while (same < a.length && same < b.length && a[same] === b[same]) same++
  return { back: a.length - same + (lost && !a.length ? 1 : 0), text: b.slice(same).join('') }
}

/** A message for the PC has little room. */
export function pieces(text: string, size = 500) {
  const all = Array.from(text)
  return Array.from({ length: Math.ceil(all.length / size) }, (_, i) => all.slice(i * size, (i + 1) * size).join(''))
}
