import assert from 'node:assert/strict'
import { test } from 'node:test'
import { grown, twin, align, free, move, resize } from '../src/widgets/widgets.ts'

const screen = { w: 1000, h: 600 }

test('widgets stay on the grid and inside the screen', () => {
  const box = { x: 100, y: 100, w: 200, h: 100 }
  assert.deepEqual(move(box, 13, -4, screen), { x: 110, y: 100, w: 200, h: 100 })
  assert.deepEqual(move(box, 5000, -5000, screen), { x: 800, y: 0, w: 200, h: 100 })
  assert.deepEqual(resize(box, 5000, -5000, screen, { w: 50, h: 40 }), { x: 100, y: 100, w: 900, h: 40 })
})

test('dragged widgets align with the screen and with each other', () => {
  const other = { x: 100, y: 100, w: 200, h: 100 }
  const mine = { x: 500, y: 400, w: 150, h: 80 }
  const near = align(mine, -397, 0, [other], screen, 8)
  assert.deepEqual(near.box, { x: 100, y: 400, w: 150, h: 80 })
  assert.deepEqual(near.guides, [{ axis: 'x', at: 100, from: 100, to: 480 }])
  // Beside it with a gap, and on the same line.
  assert.deepEqual(align(mine, -176, -303, [other], screen, 8).box, { x: 320, y: 100, w: 150, h: 80 })
  // In the middle of the screen.
  assert.deepEqual(align(mine, -78, -143, [], screen, 8).box, { x: 425, y: 260, w: 150, h: 80 })
  assert.deepEqual(align(mine, 9999, 9999, [], screen, 8).box, { x: 850, y: 520, w: 150, h: 80 })
  // As wide as to end where the other one ends.
  assert.deepEqual(align({ x: 150, y: 300, w: 100, h: 80 }, 46, 33, [other], screen, 8, { w: 50, h: 40 }).box, { x: 150, y: 300, w: 150, h: 110 })
  assert.deepEqual(align(mine, 33, 0, [], screen, 8).box, { ...mine, x: 530 })
})

test('a new widget finds a free place', () => {
  const size = { w: 300, h: 200 }
  const first = free(size, [], screen)
  assert.deepEqual(first, { x: 660, y: 80, w: 300, h: 200 })
  const second = free(size, [first], screen)
  assert.ok(second.x + second.w < first.x || second.y > first.y + first.h)
  const full = { x: 0, y: 0, ...screen }
  assert.deepEqual(free(size, [full], screen), { x: 350, y: 200, w: 300, h: 200 })
})

test('from the desktop a widget grows and gets a twin, always on the screen', () => {
  const screen = { w: 1920, h: 1080 }, least = { w: 100, h: 60 }
  const corner = { x: 1700, y: 1000, w: 200, h: 80 }
  const big = grown(corner, 1.5, screen, least)
  assert.ok(big.w > corner.w && big.x + big.w <= screen.w && big.y + big.h <= screen.h)
  const small = grown({ x: 0, y: 0, w: 110, h: 64 }, 0.2, screen, least)
  assert.deepEqual([small.w >= least.w, small.h >= least.h], [true, true])
  const one = { id: 'a', kind: 'clock', screen: 's', x: 0.1, y: 0.1, w: 0.2, h: 0.2, look: { color: '#fff' }, text: '' } as const
  const other = twin({ ...one, look: { ...one.look } }, 'b', [{ ...one, look: { ...one.look } }], screen)
  assert.equal(other.id, 'b')
  assert.deepEqual(other.look, one.look)
  assert.ok(other.x !== one.x || other.y !== one.y)
})
