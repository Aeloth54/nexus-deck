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

test('a theme dresses the widgets where nothing was chosen', () => {
  const night = { accent: '#ffb340', other: '#ffffff', back: '#0d0d0e', color: '#f5f5f5', light: false }
  const day = { accent: '#965900', other: '#1565c8', back: '#f8fafc', color: '#17202b', light: true }
  const some = (look: ReturnType<typeof full>) => [look.color, look.accent, look.second, look.back]
  assert.deepEqual(some(full({ kind: 'sound', look: {} }, night)), ['#ffffff', '#ffb340', '#ffffff', '#0d0d0e'])
  assert.deepEqual(some(full({ kind: 'clock', look: { accent: '#102030' } }, night)), ['#ffffff', '#102030', '', '#0d0d0e'])
  // Straight on the wallpaper a light theme would be too dark.
  assert.deepEqual(full({ kind: 'clock', look: {} }, day), full({ kind: 'clock', look: {} }))
  assert.deepEqual(some(full({ kind: 'note', look: {} }, day)), ['#17202b', '#965900', '', '#f8fafc'])
  assert.deepEqual(full({ kind: 'note', look: { fill: 10 } }, day), full({ kind: 'note', look: { fill: 10 } }))
})
