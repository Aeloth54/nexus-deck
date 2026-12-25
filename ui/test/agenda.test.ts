import assert from 'node:assert/strict'
import { test } from 'node:test'
import { coming, dayName, hours, marks, onDay, when, type Event } from '../src/agenda.ts'

const at = (d: number, h = 0, m = 0) => new Date(2026, 11, d, h, m).getTime()
const event = (start: number, end: number, color = '#1', day = false): Event => ({ start, end, day, title: 't', calendar: 'c', color })
const day = (d: number) => new Date(2026, 11, d)

test('an appointment is on every day it touches, and midnight ends it', () => {
  const trip = event(at(10), at(12), '#1', true)
  const night = event(at(12, 22), at(13, 6), '#2')
  const call = event(at(13), at(13), '#3')
  const all = [trip, night, call]
  assert.deepEqual([9, 10, 11, 12, 13, 14].map((d) => onDay(all, day(d)).length), [0, 1, 1, 1, 2, 0])
  assert.deepEqual(marks(all, day(1), 31).slice(8, 14), [[], ['#1'], ['#1'], ['#2'], ['#2', '#3'], []])
  assert.deepEqual(coming(all, at(12, 23)), [night, call])
})

test('hours as seen from a day', () => {
  const night = event(at(12, 22), at(13, 6))
  assert.equal(hours(night, day(12)), 'from 22:00')
  assert.equal(hours(night, day(13)), 'until 06:00')
  assert.equal(hours(event(at(12, 9, 30), at(12, 10)), day(12)), '09:30–10:00')
  assert.equal(hours(event(at(12, 9), at(12, 9)), day(12)), '09:00')
  assert.equal(hours(event(at(11, 9), at(14)), day(12)), 'All day')
  assert.equal(when(night), 'Sat 12 Dec, 22:00 – Sun 13 Dec, 06:00')
  assert.equal(when(event(at(10), at(12), '#1', true)), 'Thu 10 Dec – Fri 11 Dec')
  assert.equal(when(event(at(12, 9, 30), at(12, 10))), 'Sat 12 Dec, 09:30–10:00')
  assert.deepEqual([12, 13].map((d) => dayName(day(d), new Date(at(12, 15)))), ['Today', 'Tomorrow'])
})
