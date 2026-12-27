import assert from 'node:assert/strict'
import test from 'node:test'
import { change, gain, MARK, pieces, whole } from '../src/touch.ts'

test('a slow finger is exact, a fast one goes far', () => {
  assert.ok(gain(1, 16) < 1.4)
  assert.ok(gain(60, 16) > 3)
  assert.equal(gain(500, 1), 3.5)
  assert.deepEqual(whole(2.75), [2, 0.75])
  assert.deepEqual(whole(-1.5), [-1, -0.5])
})

test('the keyboard also corrects', () => {
  assert.deepEqual(change(MARK, `${MARK}c`), { back: 0, text: 'c' })
  assert.deepEqual(change(`${MARK}caio`, `${MARK}ciao`), { back: 3, text: 'iao' })
  assert.deepEqual(change(`${MARK}ab`, `${MARK}a`), { back: 1, text: '' })
  assert.deepEqual(change(MARK, ''), { back: 1, text: '' }, 'nothing left: the PC deletes')
  assert.deepEqual(change(`${MARK}a`, ''), { back: 1, text: '' })
  assert.deepEqual(change(`${MARK}👍`, MARK), { back: 1, text: '' })
})

test('long texts go in pieces', () => {
  assert.deepEqual(pieces('abcde', 2), ['ab', 'cd', 'e'])
  assert.deepEqual(pieces(''), [])
})
