import assert from 'node:assert/strict'
import { readdirSync, readFileSync } from 'node:fs'
import { test } from 'node:test'
import italian from '../src/it.json' with { type: 'json' }
import { tr } from '../src/tr.ts'

const holes = (text: string) => [...new Set(text.match(/\{\d\}/g))].sort().join()

test('every text has its Italian, and nothing is left over', () => {
  const files = readdirSync('src', { recursive: true, encoding: 'utf8' }).filter((f) => /\.(svelte|ts)$/.test(f) && f !== 'tr.ts')
  const used = new Set<string>()
  for (const f of files)
    for (const [, text] of readFileSync(`src/${f}`, 'utf8').matchAll(/\btr\('((?:[^'\\]|\\.)*)'/g)) used.add(text.replace(/\\'/g, "'"))
  assert.ok(used.size > 400)
  assert.deepEqual([...used].filter((text) => !(text in italian)), [])
  assert.deepEqual(Object.keys(italian).filter((text) => !used.has(text)), [])
  for (const [text, said] of Object.entries(italian)) assert.equal(holes(text), holes(said), text)
})

test('values take their place, notes stay hidden', () => {
  assert.equal(tr('{0} of {1}', 2, '{0}'), '2 of {0}')
  assert.equal(tr('Hidden#page'), 'Hidden')
})
