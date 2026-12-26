import assert from 'node:assert/strict'
import { test } from 'node:test'
import { fewer, full, paint, READY } from '../src/widgets/look.ts'

test('a look starts from its kind and keeps what was chosen', () => {
  const look = full({ kind: 'clock', look: { style: 'ring', color: '#102030', weight: null, date: false } })
  assert.deepEqual([look.style, look.color, look.weight, look.date], ['big', '#102030', 300, false])
  assert.equal(full({ kind: 'voice', look: {} }).style, 'line')
})

test('a ready look changes only the paint', () => {
  const look = full({ kind: 'clock', look: { style: 'analog', seconds: true, size: 60, ...READY.neon } })
  assert.deepEqual([look.style, look.seconds, look.size], ['analog', true, 60])
  assert.deepEqual(paint(look), READY.neon)
})

test('the bars become fewer and keep the peaks', () => {
  assert.deepEqual(fewer([10, 50, 0, 100], 2, 100), [0.5, 1])
  assert.deepEqual(fewer([0, 50], 48, 300), [0, 1])
})
