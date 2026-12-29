// Sums and units written in the search, in English and Italian: `12 più 5`, `20% of 80`, `10 km in miles`.

/** How many of the first one of its kind (metres, grams, litres…) each is. Temperatures apart. */
const units: [kind: string, size: number, show: string, names: string][] = [
  ['length', 1, 'm', 'm metre metres meter meters metro metri'],
  ['length', 0.001, 'mm', 'mm millimetre millimetres millimeter millimeters millimetro millimetri'],
  ['length', 0.01, 'cm', 'cm centimetre centimetres centimeter centimeters centimetro centimetri'],
  ['length', 1000, 'km', 'km kilometre kilometres kilometer kilometers chilometro chilometri'],
  ['length', 0.0254, 'in', 'inch inches pollice pollici " in'],
  ['length', 0.3048, 'ft', 'ft foot feet piede piedi'],
  ['length', 0.9144, 'yd', 'yd yard yards iarda iarde'],
  ['length', 1609.344, 'mi', 'mi mile miles miglio miglia'],
  ['mass', 1, 'g', 'g gram grams grammo grammi'],
  ['mass', 0.001, 'mg', 'mg milligram milligrams milligrammo milligrammi'],
  ['mass', 100, 'hg', 'hg etto etti'],
  ['mass', 1000, 'kg', 'kg kilo kilos chilo chili kilogram kilograms chilogrammo chilogrammi'],
  ['mass', 1e6, 't', 't ton tons tonne tonnes tonnellata tonnellate'],
  ['mass', 28.349523125, 'oz', 'oz ounce ounces oncia once'],
  ['mass', 453.59237, 'lb', 'lb lbs pound pounds libbra libbre'],
  ['volume', 1, 'l', 'l litre litres liter liters litro litri'],
  ['volume', 0.001, 'ml', 'ml millilitre millilitres milliliter milliliters millilitro millilitri'],
  ['volume', 0.01, 'cl', 'cl centilitre centilitres centilitro centilitri'],
  ['volume', 3.785411784, 'gal', 'gal gallon gallons gallone galloni'],
  ['volume', 0.2365882365, 'cups', 'cup cups'],
  ['speed', 1, 'm/s', 'm/s'],
  ['speed', 1 / 3.6, 'km/h', 'km/h kmh'],
  ['speed', 0.44704, 'mph', 'mph'],
  ['speed', 1852 / 3600, 'kn', 'kn knot knots nodo nodi'],
  ['time', 1, 's', 's sec second seconds secondo secondi'],
  ['time', 60, 'min', 'min minute minutes minuto minuti'],
  ['time', 3600, 'h', 'h hour hours ora ore'],
  ['time', 86400, 'd', 'd day days giorno giorni'],
  ['time', 604800, 'w', 'week weeks settimana settimane'],
  ['data', 1, 'B', 'b byte bytes'],
  ['data', 1e3, 'KB', 'kb'], ['data', 1e6, 'MB', 'mb'], ['data', 1e9, 'GB', 'gb'], ['data', 1e12, 'TB', 'tb'],
  ['data', 2 ** 10, 'KiB', 'kib'], ['data', 2 ** 20, 'MiB', 'mib'], ['data', 2 ** 30, 'GiB', 'gib'], ['data', 2 ** 40, 'TiB', 'tib'],
  ['power', 1, 'W', 'w watt watts'], ['power', 1000, 'kW', 'kw'], ['power', 735.49875, 'hp', 'hp cv horsepower cavalli'],
  ['heat', 0, '°C', '°c c celsius'], ['heat', 0, '°F', '°f f fahrenheit'], ['heat', 0, 'K', 'k kelvin'],
]
const known = new Map(units.flatMap((u) => u[3].split(' ').map((name) => [name, u] as const)))

/** `1.234,5` and `1,234.5`; alone, a point or comma begins the decimals, unless it's the one for the thousands. */
function number(text: string, comma: boolean): number {
  const last = Math.max(text.lastIndexOf(','), text.lastIndexOf('.'))
  if (last < 0) return Number(text)
  const mark = text[last]
  const other = mark === ',' ? '.' : ','
  const whole = text.slice(0, last)
  const thousands = !whole.includes(other) && (whole.includes(mark) || (mark === ',' && !comma && /^[1-9]\d{0,2},\d{3}$/.test(text)))
  if (thousands) return /^\d{1,3}([.,]\d{3})+$/.test(text) ? Number(text.replace(/[.,]/g, '')) : NaN
  if (whole.includes(other) && !new RegExp(`^\\d{1,3}(\\${other}\\d{3})+$`).test(whole)) return NaN
  return Number(`${whole.replace(/[.,]/g, '')}.${text.slice(last + 1)}`)
}

const words: [RegExp, string][] = [
  [/\b(?:diviso per|divided by|diviso|over|fratto)(?![\p{L}])/gu, '/'],
  [/\b(?:moltiplicato per|multiplied by|times|per)(?![\p{L}])/gu, '*'],
  [/\b(?:più|piu|plus)(?![\p{L}])/gu, '+'],
  [/\b(?:meno|minus)(?![\p{L}])/gu, '-'],
  [/\b(?:alla|elevato alla|elevato a|to the power of)(?![\p{L}])/gu, '^'],
  [/\b(?:radice quadrata di|radice di|radice|square root of|sqrt)(?![\p{L}])/gu, '√'],
  [/(?:\bper ?cento|\bpercento|\bpercent)(?![\p{L}])/gu, '%'],
  [/%\s*(?:di|of|del|dello|dell'|della)(?![\p{L}])/gu, '%*'],
  [/[×·]/g, '*'], [/[÷:]/g, '/'], [/[−–]/g, '-'], [/\*\*/g, '^'], [/(?<=[\d)%\s])x(?=[\s\d(√-])/g, '*'],
]

/** The value, or nothing if it isn't a sum. `count`: how many operations it has. */
function sum(text: string, comma: boolean): { value: number; count: number } | null {
  // 21:30 is a time, not a division.
  if (/(?<!\d)([01]?\d|2[0-3]):[0-5]\d(?!\d)/.test(text)) return null
  // The per cent before the "per".
  let line = text.replace(/\bper ?cento\b/g, '%')
  for (const [word, sign] of words) line = line.replace(word, sign)
  const parts = line.match(/\d+(?:[.,]\d+)*|[.,]\d+|[-+*/^%()√]|π|\bpi\b|\S/gi) ?? []
  let at = 0
  let count = 0
  interface Value { n: number; percent: boolean }
  const fail = () => { throw new Error('not a sum') }
  function one(): Value {
    const part = parts[at++]
    if (part === undefined) return fail()
    if (part === '-') return { n: -power().n, percent: false }
    if (part === '+') return power()
    if (part === '√') return (count++, { n: Math.sqrt(one().n), percent: false })
    if (part === '(') {
      const inside = add()
      if (parts[at++] !== ')') fail()
      return { n: inside, percent: false }
    }
    if (/^(π|pi)$/i.test(part)) return { n: Math.PI, percent: false }
    if (!/^[\d.,]/.test(part)) fail()
    const n = number(part, comma)
    return Number.isNaN(n) ? fail() : { n, percent: false }
  }
  function power(): Value {
    let value = one()
    if (parts[at] === '^') value = (at++, count++, { n: value.n ** power().n, percent: false })
    if (parts[at] === '%') value = (at++, count++, { n: value.n / 100, percent: true })
    return value
  }
  function times(): Value {
    let value = power()
    while (parts[at] === '*' || parts[at] === '/') {
      const by = parts[at++] === '*'
      const next = power().n
      count++
      value = { n: by ? value.n * next : value.n / next, percent: false }
    }
    return value
  }
  function add(): number {
    let total = times().n
    while (parts[at] === '+' || parts[at] === '-') {
      const sign = parts[at++] === '+' ? 1 : -1
      const next = times()
      count++
      // `100 + 20%` is 120.
      total += sign * (next.percent ? total * next.n : next.n)
    }
    return total
  }
  try {
    const value = add()
    return at === parts.length && Number.isFinite(value) ? { value, count } : null
  } catch {
    return null
  }
}

const heat = { '°C': [1, 0], '°F': [5 / 9, -32], K: [1, -273.15] } as Record<string, [number, number]>

function change(text: string, comma: boolean): { value: number; unit: string } | null {
  const found = /^(.*?[\d)])\s*([^\d\s]+)\s+(?:(?:in|to|into|a|as)\s+)?(\S+)$/u.exec(text)
  const [from, to] = [known.get(found?.[2] ?? ''), known.get(found?.[3] ?? '')]
  const many = found && sum(found[1], comma)
  if (!many || !from || !to || from === to || from[0] !== to[0]) return null
  if (from[0] !== 'heat') return { value: (many.value * from[1]) / to[1], unit: to[2] }
  const [a, b] = [heat[from[2]], heat[to[2]]]
  return { value: ((many.value + a[1]) * a[0]) / b[0] - b[1], unit: to[2] }
}

/** `show` to read, `copy` to paste somewhere else. `comma`: the decimals are written after a comma. */
export function calc(text: string, comma: boolean): { show: string; copy: string } | null {
  const line = text.trim().toLowerCase().replace(/=$/, '').trim()
  if (!/[\dπ]|\bpi\b/.test(line) || line.length > 200) return null
  const changed = change(line, comma)
  const summed = changed ? null : sum(line, comma)
  // A number alone, or a date.
  if (!changed && (!summed?.count || /^\d{1,4}([-/.])\d{1,2}\1\d{1,4}$/.test(line))) return null
  const value = changed?.value ?? summed!.value
  // Without the errors of the machine: 0.1 + 0.2.
  const n = Number(value.toPrecision(changed ? 7 : 12))
  const unit = changed ? ` ${changed.unit}` : ''
  if (n && (Math.abs(n) >= 1e15 || Math.abs(n) < 1e-6)) {
    const said = String(n).replace('.', comma ? ',' : '.')
    return { show: said + unit, copy: said }
  }
  const write = (useGrouping: boolean) => n.toLocaleString(comma ? 'it-IT' : 'en-GB', { maximumFractionDigits: 10, useGrouping })
  return { show: write(true) + unit, copy: write(false) }
}
