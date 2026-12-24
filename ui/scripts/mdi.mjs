// Puts Home Assistant's icons (Material Design Icons, Apache 2.0 license) in a single file: name
// and path.
import { readdirSync, readFileSync, writeFileSync } from 'node:fs'
const from = new URL('../node_modules/@mdi/svg/svg/', import.meta.url)
const lines = readdirSync(from).sort().map((f) => `${f.slice(0, -4)} ${readFileSync(new URL(f, from), 'utf8').match(/ d="([^"]+)"/)[1]}`)
writeFileSync(new URL('../../crates/nexus-server/assets/mdi.txt', import.meta.url), lines.join('\n') + '\n')
console.log(lines.length)
