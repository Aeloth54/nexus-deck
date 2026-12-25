import assert from 'node:assert/strict'
import { test } from 'node:test'
import { calc } from '../src/bar/calc.ts'

const italian = (text: string) => calc(text, true)?.show
const english = (text: string) => calc(text, false)?.show

test('sums, in words too', () => {
  const sums: Record<string, string> = {
    '12 più 5': '17', '12+5': '17', '12 piu 5 =': '17', '7 per 8': '56', '3 x 4': '12', '3x4': '12', '10 diviso 4': '2,5', '10 meno 12': '-2',
    '2 + 3 * 4': '14', '(2 + 3) * 4': '20', '2^10': '1.024', '2 alla 3': '8', '-2^2': '-4', 'radice di 81': '9', '0,1 + 0,2': '0,3',
    '1.234,5 * 2': '2.469', '1.5 * 2': '3', '20% di 80': '16', '20 per cento di 80': '16', '100 + 20%': '120', '100 - 20%': '80', '50%': '0,5',
    '2 * pi': '6,2831853072',
  }
  for (const [text, result] of Object.entries(sums)) assert.equal(italian(text), result, text)
  assert.equal(english('1,234.5 times 2'), '2,469')
  assert.equal(english('1,000 + 1'), '1,001')
  assert.equal(english('20 percent of 80'), '16')
  assert.equal(english('10 divided by 4'), '2.5')
  assert.equal(calc('1000 * 1000,5', true)?.copy, '1000500')
})

test('units', () => {
  assert.equal(italian('10 km in miglia'), '6,213712 mi')
  assert.equal(italian('5 kg lb'), '11,02311 lb')
  assert.equal(english('72 f to c'), '22.22222 °C')
  assert.equal(italian('100 c in f'), '212 °F')
  assert.equal(english('5 in in cm'), '12.7 cm')
  assert.equal(italian('2 ore in minuti'), '120 min')
  assert.equal(italian('(2+3) m in cm'), '500 cm')
  assert.equal(italian('10 km in kg'), undefined)
})

test('words, names and dates are not sums', () => {
  for (const text of ['', 'foto', '2024', 'foto 2024', '12-05-2024', '1/2/2024', '192.168.1.1', '7zip', '5 +', '1/0', '3d print', 'c:\\a', '10 100', 'windows 11', 'per', '1.2.3 + 1'])
    assert.equal(italian(text), undefined, text)
})
