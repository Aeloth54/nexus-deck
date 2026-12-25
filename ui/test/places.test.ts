import assert from 'node:assert/strict'
import { test } from 'node:test'
import { cut, even, read, written, zones } from '../src/studio/places.ts'

test('columns fill the screen, and come back from their name', () => {
  for (const n of [1, 2, 3, 4, 5]) assert.equal(even(n).reduce((sum, c) => sum + c.w, 0), 24)
  const mine = read('7:1,10:2,7:1')
  assert.equal(written(mine), '7:1,10:2,7:1')
  assert.deepEqual(zones(mine), [[0, 0, 7, 24], [7, 0, 10, 12], [7, 12, 10, 12], [17, 0, 7, 24]])
})
test('a line moves only the columns beside it, and leaves them some room', () => {
  assert.equal(written(cut(even(3), 0, 5.2)), '5:1,11:1,8:1')
  assert.equal(written(cut(even(3), 1, 100)), '8:1,13:1,3:1')
})
