import assert from 'node:assert/strict'
import { test } from 'node:test'
import { guess, nameOf } from '../src/tongue.ts'

test('the language of a spoken question', () => {
  // The phone in English, in Italy.
  assert.equal(guess('en-IT', 'en'), 'it-IT')
  assert.equal(guess('it-IT', 'en'), 'it-IT')
  assert.equal(guess('de-AT', 'en'), 'de-AT')
  assert.equal(guess('en-GB', 'it'), 'en-GB')
  assert.equal(guess('en', 'it'), 'it')
  assert.equal(guess('', 'en'), 'en')
  assert.equal(nameOf('it-IT', 'en', true), 'Italian')
  assert.equal(nameOf('it-IT', 'it', true), 'Italiano')
})
