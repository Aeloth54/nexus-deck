// Nexus tried by hand in Windows Sandbox, a clean Windows that forgets everything when it closes.
//   node tools/sandbox/box.mjs start [installer]   opens it, without network, with the installer inside
//   node tools/sandbox/box.mjs run "Take-Shot a"   runs PowerShell there (functions in guest.ps1)
//   node tools/sandbox/box.mjs run -f file.ps1
// Pictures and logs arrive in target/box/out, or in the folder NEXUS_BOX says.
import { spawn } from 'node:child_process'
import { copyFileSync, existsSync, mkdirSync, readdirSync, readFileSync, renameSync, rmSync, writeFileSync } from 'node:fs'
import { join, resolve } from 'node:path'

const root = resolve(import.meta.dirname, '../..')
const box = resolve(process.env.NEXUS_BOX ?? join(root, 'target/box'))
const sleep = (ms) => new Promise((done) => setTimeout(done, ms))
async function until(file, seconds) {
  for (let i = 0; i < seconds * 10; i++) {
    if (existsSync(file)) return true
    await sleep(100)
  }
  return false
}

const [what, ...rest] = process.argv.slice(2)
if (what === 'start') {
  const bundle = join(root, 'target/rel/release/bundle/nsis')
  const version = readFileSync(join(root, 'Cargo.toml'), 'utf8').match(/^version = "(.+)"/m)[1]
  const installer = rest[0] ?? join(bundle, `Nexus_${version}_x64-setup.exe`)
  rmSync(box, { recursive: true, force: true })
  for (const dir of ['in', 'out']) mkdirSync(join(box, dir), { recursive: true })
  copyFileSync(installer, join(box, 'setup.exe'))
  for (const file of ['guest.ps1', 'props.ps1']) copyFileSync(join(import.meta.dirname, file), join(box, file))
  // The engine of the windows, from this PC: the sandbox has no network to download it.
  const engine = 'C:\\Program Files (x86)\\Microsoft\\EdgeWebView\\Application'
  const latest = readdirSync(engine).filter((d) => /^\d+\./.test(d)).sort((a, b) => a.localeCompare(b, 'en', { numeric: true })).at(-1)
  const map = (host, guest, only) => `<MappedFolder><HostFolder>${host}</HostFolder><SandboxFolder>${guest}</SandboxFolder><ReadOnly>${only}</ReadOnly></MappedFolder>`
  writeFileSync(join(box, 'nexus.wsb'), `<Configuration><Networking>Disable</Networking><ClipboardRedirection>Disable</ClipboardRedirection><AudioInput>Disable</AudioInput><VideoInput>Disable</VideoInput><PrinterRedirection>Disable</PrinterRedirection><MemoryInMB>4096</MemoryInMB><MappedFolders>${map(box, 'C:\\box', false)}${map(join(engine, latest), 'C:\\webview', true)}</MappedFolders><LogonCommand><Command>powershell -NoProfile -ExecutionPolicy Bypass -WindowStyle Hidden -File C:\\box\\guest.ps1</Command></LogonCommand></Configuration>`)
  spawn('C:\\Windows\\System32\\WindowsSandbox.exe', [join(box, 'nexus.wsb')], { detached: true, stdio: 'ignore' }).unref()
  console.log((await until(join(box, 'out/ready.txt'), 90)) ? 'ready' : 'no answer yet')
} else if (what === 'run') {
  const code = rest[0] === '-f' ? readFileSync(rest[1], 'utf8') : rest.join(' ')
  const id = `c${Date.now()}`
  writeFileSync(join(box, 'in', `${id}.part`), code)
  renameSync(join(box, 'in', `${id}.part`), join(box, 'in', `${id}.ps1`))
  const answer = join(box, 'out', `${id}.txt`)
  if (await until(answer, 60)) {
    console.log(readFileSync(answer, 'utf8').trim())
    rmSync(answer)
  } else console.log('no answer in 60 seconds')
} else console.log('start | run')
