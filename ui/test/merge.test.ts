import assert from 'node:assert/strict'
import { test } from 'node:test'
import { merge } from '../src/studio/merge.ts'

const page = (...buttons: unknown[]) => ({ rows: 2, cols: 2, buttons })
const base = { active_page: 'A', pages: { A: page({ name: 'Luce', icon: 'x' }, { name: 'Due' }), B: page() } }
const copy = () => structuredClone(base) as any

test('two different edits both stay', () => {
  const [mine, theirs] = [copy(), copy()]
  mine.pages.A.buttons[1].name = 'Mio'
  mine.pages.A.buttons[0].icon = 'y'
  theirs.pages.A.buttons[0].name = 'Luce sala'
  theirs.pages.C = page()
  const made = merge(base, mine, theirs)
  assert.deepEqual(made.pages.A.buttons, [{ name: 'Luce sala', icon: 'y' }, { name: 'Mio' }])
  assert.deepEqual(Object.keys(made.pages), ['A', 'B', 'C'])
})

test('on the same thing mine counts', () => {
  const [mine, theirs] = [copy(), copy()]
  mine.active_page = 'B'
  theirs.active_page = 'C'
  mine.pages.A.buttons[0] = null
  theirs.pages.A.buttons[0].name = 'Altro'
  const made = merge(base, mine, theirs)
  assert.equal(made.active_page, 'B')
  assert.deepEqual(made.pages.A.buttons, [null, { name: 'Due' }])
})

test('additions and deletions', () => {
  const [mine, theirs] = [copy(), copy()]
  mine.pages.A.buttons.push({ name: 'Mio' })
  theirs.pages.A.buttons.push({ name: 'Suo' })
  delete mine.pages.B
  const made = merge(base, mine, theirs)
  assert.deepEqual(made.pages.A.buttons.map((b: any) => b.name), ['Luce', 'Due', 'Mio', 'Suo'])
  assert.deepEqual(Object.keys(made.pages), ['A'])
})

test("the order of the pages belongs to whoever changed it", () => {
  const turned = { ...copy(), pages: { B: base.pages.B, A: base.pages.A } }
  const other = copy()
  other.active_page = 'B'
  assert.deepEqual(Object.keys(merge(base, turned, other).pages), ['B', 'A'])
  assert.deepEqual(Object.keys(merge(base, other, turned).pages), ['B', 'A'])
})

test('lists of things with an id are merged one by one', () => {
  const [a, b, c] = [{ id: '1', n: 1 }, { id: '2', n: 1 }, { id: '3', n: 1 }]
  assert.deepEqual(merge([a, b], [{ ...a, n: 5 }, b], [a, b, c]), [{ ...a, n: 5 }, b, c])
  assert.deepEqual(merge([a, b], [b], [a, { ...b, n: 7 }]), [{ ...b, n: 7 }])
  assert.deepEqual(merge([a, b], [b, a], [a, b]), [b, a])
})
