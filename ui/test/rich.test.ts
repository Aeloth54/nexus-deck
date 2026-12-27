import assert from 'node:assert/strict'
import test from 'node:test'
import { blocks, isQuestion, pieces } from '../src/bar/rich.ts'

test('bold, code and addresses', () => {
  assert.deepEqual(pieces('a **b c** `d*` 2 * 3 ** 4'), [{ text: 'a ' }, { text: 'b c', kind: 'b' }, { text: ' ' }, { text: 'd*', kind: 'code' }, { text: ' 2 * 3 ** 4' }])
  assert.deepEqual(pieces('[here](https://a.it/x)'), [{ text: 'here (https://a.it/x)' }])
  assert.deepEqual(pieces('<img src=x onerror=1>'), [{ text: '<img src=x onerror=1>' }])
})

test('paragraphs, lists and code still being written', () => {
  const all = blocks('One\ntwo\n\n1. a\n   - b\n2. c\n\nEnd\n```js\nlet a\n\nlet b')
  assert.deepEqual(all.map((b) => b.kind), ['p', 'ol', 'p', 'code'])
  assert.equal(all[1].kind === 'ol' && all[1].items.map((i) => `${i.deep}`).join(), 'false,true,false')
  assert.equal(all[3].kind === 'code' && all[3].text, 'let a\n\nlet b')
  assert.equal(blocks('- a\n\n- b').length, 1)
  assert.deepEqual(blocks(''), [])
})

test('what looks like a question', () => {
  for (const yes of ['perché il cielo è blu', 'what is a fader', 'relatività in breve?', 'Come si cuoce il riso']) assert.ok(isQuestion(yes), yes)
  for (const no of ['meteo lisbona', 'come', 'chi siamo', 'whatsapp web login', 'c:\\a?', 'spotify']) assert.ok(!isQuestion(no), no)
})
