/** How long the PC still stays awake: `1:05` hours, or `12'` minutes. Nothing if it's for good or over. */
export function remains(until: number, now: number): string {
  const minutes = Math.ceil((until - now) / 60_000)
  if (!until || minutes <= 0) return ''
  return minutes < 60 ? `${minutes}\u2032` : `${Math.floor(minutes / 60)}:${String(minutes % 60).padStart(2, '0')}`
}
