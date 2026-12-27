/** Which line is being sung at that moment; -1 before the first. */
export function lineAt(lines: [number, string][], ms: number): number {
  let low = 0, high = lines.length
  while (low < high) {
    const middle = (low + high) >> 1
    if (lines[middle][0] <= ms) low = middle + 1
    else high = middle
  }
  return low - 1
}

/** Without times the words go by with the song, all the same. */
export const lineBy = (count: number, position: number, length: number) =>
  length > 0 ? Math.min(count - 1, Math.max(0, Math.floor((position / length) * count))) : 0
