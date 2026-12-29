import assert from 'node:assert/strict'
import { test } from 'node:test'
import { desksOf, kept, shifted, sized, spread, type Scene, type Spot } from '../src/studio/scenes.ts'

const spot = (title: string, more: Partial<Spot> = {}): Spot => ({ path: 'a', exe: 'a.exe', name: 'A', title, screen: '', part: [0, 0, 1, 1], state: 'normal', open: [], fresh: false, desk: null, ...more })
const scene = (more: Partial<Scene>): Scene => ({ id: '', name: '', icon: '', windows: [], alone: false, audio: null, lights: null, walls: null, page: null, home: null, desk: null, at: null, days: [], boot: false, ...more })

test('an updated scene keeps what was chosen', () => {
  const old = scene({ id: 'x', name: 'Work', page: 'P', lights: { m: 10 }, windows: [spot('one', { open: ['1'] }), spot('two', { open: ['2'], fresh: true })] })
  const now = scene({ walls: 'w', lights: { m: 70 }, windows: [spot('two'), spot('new'), spot('third')] })
  const next = kept(old, now)
  assert.deepEqual(next.windows.map((w) => [w.title, w.open, w.fresh]), [['two', ['2'], true], ['new', ['1'], false], ['third', [], false]])
  assert.deepEqual([next.id, next.name, next.page, next.walls, next.lights], ['x', 'Work', 'P', null, { m: 70 }])
})

test('a window dragged stays on its screen and sticks to the halves', () => {
  assert.deepEqual(shifted([0.2, 0.2, 0.5, 0.5], 0.29, 9), [0.5, 0.5, 0.5, 0.5])
  assert.deepEqual(shifted([0.2, 0.2, 0.5, 0.5], -9, 0, true), [0, 0.2, 0.5, 0.5])
  assert.deepEqual(sized([0.5, 0, 0.2, 0.2], 9, 0.295), [0.5, 0, 0.5, 0.5])
  assert.deepEqual(sized([0, 0, 0.5, 0.5], -9, 0), [0, 0, 0.1, 0.5])
})

test('an updated scene keeps its desktops, or keeps leaving them alone', () => {
  const now = scene({ desk: 1, windows: [spot('one', { desk: 0 }), spot('two', { desk: 1 })] })
  const plain = kept(scene({ windows: [spot('old')] }), now)
  assert.deepEqual([plain.windows.map((w) => [w.title, w.desk]), desksOf(plain)], [[['two', null]], 0])
  const far = kept(scene({ desk: 2, windows: [spot('old', { desk: 0 })] }), now)
  assert.deepEqual([far.windows.map((w) => w.desk), far.desk, desksOf(far)], [[0, 1], 2, 3])
  spread(far, false)
  assert.equal(desksOf(far), 0)
})
