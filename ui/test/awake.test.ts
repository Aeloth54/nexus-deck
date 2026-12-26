import assert from 'node:assert/strict'
import { test } from 'node:test'
import { remains } from '../src/bar/awake.ts'

test('how long the PC still stays awake', () => {
  const after = (minutes: number) => remains(1_000_000 + minutes * 60_000, 1_000_000)
  assert.equal(after(120), '2:00')
  assert.equal(after(64.2), '1:05')
  assert.equal(after(0.4), '1\u2032')
  assert.equal(after(-3), '')
  assert.equal(remains(0, 5), '')
})
