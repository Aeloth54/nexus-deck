// HMAC-SHA256: on an http page the browser doesn't offer `crypto.subtle`.

const K = new Uint32Array(64)
const START = new Uint32Array(8)
{
  // The constants are the decimals of the cube and square roots of the first prime numbers.
  const root = (n: number, power: number) => ((n ** power) % 1) * 2 ** 32
  let found = 0
  for (let n = 2; found < 64; n++) {
    let prime = true
    for (let d = 2; d * d <= n; d++) if (n % d === 0) prime = false
    if (!prime) continue
    if (found < 8) START[found] = root(n, 1 / 2)
    K[found++] = root(n, 1 / 3)
  }
}

function sha256(data: Uint8Array): Uint8Array {
  const blocks = new Uint8Array(Math.ceil((data.length + 9) / 64) * 64)
  blocks.set(data)
  blocks[data.length] = 0x80
  const view = new DataView(blocks.buffer)
  view.setUint32(blocks.length - 4, data.length * 8)
  const h = START.slice()
  const w = new Uint32Array(64)
  const turn = (x: number, n: number) => (x >>> n) | (x << (32 - n))
  for (let at = 0; at < blocks.length; at += 64) {
    for (let i = 0; i < 64; i++) {
      if (i < 16) {
        w[i] = view.getUint32(at + i * 4)
        continue
      }
      const [a, b] = [w[i - 15], w[i - 2]]
      const s0 = turn(a, 7) ^ turn(a, 18) ^ (a >>> 3)
      const s1 = turn(b, 17) ^ turn(b, 19) ^ (b >>> 10)
      w[i] = w[i - 16] + s0 + w[i - 7] + s1
    }
    const v = h.slice()
    for (let i = 0; i < 64; i++) {
      const [a, b, c, , e, f, g] = v
      const s1 = turn(e, 6) ^ turn(e, 11) ^ turn(e, 25)
      const one = (v[7] + s1 + ((e & f) ^ (~e & g)) + K[i] + w[i]) | 0
      const s0 = turn(a, 2) ^ turn(a, 13) ^ turn(a, 22)
      const two = (s0 + ((a & b) ^ (a & c) ^ (b & c))) | 0
      v.copyWithin(1, 0, 7)
      v[4] += one
      v[0] = one + two
    }
    for (let i = 0; i < 8; i++) h[i] += v[i]
  }
  const out = new DataView(new ArrayBuffer(32))
  h.forEach((n, i) => out.setUint32(i * 4, n))
  return new Uint8Array(out.buffer)
}

/** As in the engine (`phones.rs`) and in the app (`Pc.kt`): in hexadecimal. */
export function hmac(key: string, text: string): string {
  const code = new TextEncoder()
  const block = new Uint8Array(64)
  const own = code.encode(key)
  block.set(own.length > 64 ? sha256(own) : own)
  const join = (pad: number, rest: Uint8Array) => {
    const all = new Uint8Array(64 + rest.length)
    all.set(block.map((b) => b ^ pad))
    all.set(rest, 64)
    return sha256(all)
  }
  return Array.from(join(0x5c, join(0x36, code.encode(text))), (b) => b.toString(16).padStart(2, '0')).join('')
}
