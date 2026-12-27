import assert from 'node:assert/strict'
import { test } from 'node:test'
import { lineAt, lineBy } from '../src/song.ts'

test('the line follows the song', () => {
  const lines: [number, string][] = [[1000, 'a'], [2000, 'b'], [2000, 'c'], [5000, 'd']]
  assert.deepEqual([0, 999, 1000, 1999, 2000, 4999, 5000, 9e9].map((ms) => lineAt(lines, ms)), [-1, -1, 0, 0, 2, 2, 3, 3])
  assert.equal(lineAt([], 100), -1)
  assert.deepEqual([lineBy(10, 0, 100), lineBy(10, 55, 100), lineBy(10, 100, 100), lineBy(10, 5, 0)], [0, 5, 9, 0])
})
