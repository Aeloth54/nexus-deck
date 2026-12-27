import assert from 'node:assert/strict'
import { test } from 'node:test'
import { fitting, full, paint, READY, spread } from '../src/widgets/look.ts'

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

test('the bars become fewer and keep the peaks, or more without steps', () => {
  assert.deepEqual(spread([10, 50, 0, 100], 2, 100), [0.5, 1])
  assert.deepEqual(spread([0, 50], 2, 300), [0, 1])
  assert.deepEqual(spread([0, 100], 5, 100), [0, 0.25, 0.5, 0.75, 1])
})

test('a wider wave has more bars, a taller ring too', () => {
  const bars = { style: 'rise', bars: 48 }
  assert.equal(fitting('sound', bars, { w: 460, h: 140 }), 48)
  assert.equal(fitting('sound', bars, { w: 460, h: 700 }), 48)
  assert.equal(fitting('sound', bars, { w: 3440, h: 140 }), 359)
  assert.equal(fitting('sound', { style: 'ring', bars: 48 }, { w: 3440, h: 280 }), 96)
  assert.equal(fitting('voice', { style: 'line', bars: 6 }, { w: 140, h: 50 }), 6)
})
