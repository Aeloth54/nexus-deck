import assert from 'node:assert/strict'
import { test } from 'node:test'
import { apps, dayOf, long, top, total, week } from '../src/studio/hours.ts'

test('a week starts on Monday, also across years and on Sundays', () => {
  const days = (d: Date, back: number) => week(d, back).map(dayOf)
  assert.deepEqual([days(new Date(2027, 0, 3), 0)[0], days(new Date(2027, 0, 3), 0)[6]], ['2026-12-28', '2027-01-03'])
  assert.equal(days(new Date(2026, 11, 28), 0)[0], '2026-12-28')
  assert.equal(days(new Date(2026, 11, 28), 1)[0], '2026-12-21')
})

test('apps are added up over the days', () => {
  const days = { a: { x: 100, y: 30 }, b: { x: 50, z: 4000 } }
  assert.deepEqual(apps(days, ['a', 'b', 'c']), [['z', 4000], ['x', 150]])
  assert.deepEqual([total(days, 'a'), total(days, 'c')], [130, 0])
  assert.deepEqual([long(59), long(3600), long(5430)], ['1 min', '1 h', '1 h 31 min'])
  assert.deepEqual([top(0), top(3601), top(30 * 3600)], [1, 2, 24])
})
