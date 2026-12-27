import assert from 'node:assert/strict'
import { test } from 'node:test'
import { kept, type Scene, type Spot } from '../src/studio/scenes.ts'

const spot = (title: string, more: Partial<Spot> = {}): Spot => ({ path: 'a', exe: 'a.exe', name: 'A', title, screen: '', part: [0, 0, 1, 1], state: 'normal', open: [], fresh: false, ...more })
const scene = (more: Partial<Scene>): Scene => ({ id: '', name: '', icon: '', windows: [], alone: false, audio: null, lights: null, walls: null, page: null, home: null, ...more })

test('an updated scene keeps what was chosen', () => {
  const old = scene({ id: 'x', name: 'Work', page: 'P', lights: { m: 10 }, windows: [spot('one', { open: ['1'] }), spot('two', { open: ['2'], fresh: true })] })
  const now = scene({ walls: 'w', lights: { m: 70 }, windows: [spot('two'), spot('new'), spot('third')] })
  const next = kept(old, now)
  assert.deepEqual(next.windows.map((w) => [w.title, w.open, w.fresh]), [['two', ['2'], true], ['new', ['1'], false], ['third', [], false]])
  assert.deepEqual([next.id, next.name, next.page, next.walls, next.lights], ['x', 'Work', 'P', null, { m: 70 }])
})
