import assert from 'node:assert/strict'
import { createHmac, randomBytes } from 'node:crypto'
import { test } from 'node:test'
import { hmac } from '../src/hmac.ts'

test('the signature is the standard one (RFC 4231, case 2)', () => {
  assert.equal(hmac('Jefe', 'what do ya want for nothing?'), '5bdcc146bf60754e6a042426089575c75a003f089d2739839dec58b964ec3843')
})

test('of any length, same as Node\'s', () => {
  for (let n = 0; n < 200; n++) {
    const [key, text] = [randomBytes(n >> 1).toString('hex'), randomBytes(n).toString('base64')]
    assert.equal(hmac(key, text), createHmac('sha256', key).update(text).digest('hex'), `lunghezza ${n}`)
  }
})
