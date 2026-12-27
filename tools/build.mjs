// Builds the Nexus installer: `node tools/build.mjs`. This PC's paths (user name included)
// don't end up in the program. If `~/.nexus-firma` (or the `NEXUS_FIRMA` folder) has
// `aggiornamenti.key`, the installer is signed too. `--own`: only for the PC of who builds it, with
// what the others don't get (`claude-plan`); it's named `_own` and never signed.
import { execFileSync } from 'node:child_process'
import { copyFileSync, existsSync, readdirSync, readFileSync, renameSync, rmSync } from 'node:fs'
import { homedir } from 'node:os'
import { join, resolve } from 'node:path'

const own = process.argv.includes('--own')
const root = resolve(import.meta.dirname, '..')
const target = join(root, 'target', 'rel')
const app = join(root, 'crates', 'nexus-app')
const home = homedir()
// The last one that matches wins: from the most general to the most specific.
const paths = [[home, '~'], [process.env.RUSTUP_HOME ?? join(home, '.rustup'), 'rustup'], [process.env.CARGO_HOME ?? join(home, '.cargo'), 'cargo'], [root, 'nexus']]
const flags = paths.map(([from, to]) => `--remap-path-prefix=${from}=${to}`)
flags.push('-Clink-arg=/PDBALTPATH:%_PDB%')
const run = (args, env = {}) => execFileSync('cargo', args, { cwd: app, stdio: 'inherit', env: { ...process.env, CARGO_TARGET_DIR: target, ...env } })

const out = join(target, 'release', 'bundle', 'nsis')
const version = readFileSync(join(root, 'Cargo.toml'), 'utf8').match(/^version = "(.+)"/m)[1]
const file = join(out, `Nexus_${version}_x64-setup.exe`)
for (const old of [file, `${file}.sig`]) rmSync(old, { force: true })
run(['tauri', 'build', ...(own ? ['--features', 'claude-plan'] : [])], { CARGO_ENCODED_RUSTFLAGS: flags.join('\x1f') })

const exe = readFileSync(join(target, 'release', 'nexus.exe'))
const user = home.split(/[\\/]/).at(-1)
for (const code of ['latin1', 'utf16le']) {
  for (const path of [`Users\\${user}`, `Users/${user}`, `Users\\\\${user}`]) {
    if (exe.includes(Buffer.from(path, code))) throw new Error(`"${path}" was left in the program`)
  }
}

if (own) {
  // With the usual name it could be published by mistake.
  renameSync(file, file.replace('_x64-setup', '_own'))
  console.log(`Nexus_${version}_own.exe`)
  process.exit()
}
const key = join(process.env.NEXUS_FIRMA ?? join(home, '.nexus-firma'), 'aggiornamenti.key')
if (existsSync(key)) run(['tauri', 'signer', 'sign', '--app-version', version, '-f', key, '-p', process.env.NEXUS_FIRMA_PASSWORD ?? '', file])
else console.log('No key: the installer is not signed, other Nexus copies won\'t accept it as an update.')
// Published beside the installer, always with the same name: the links to it don't change.
copyFileSync(join(root, 'crates', 'nexus-server', 'assets', 'nexus.apk'), join(out, 'Nexus.apk'))
console.log(readdirSync(out).filter((f) => f.includes(version) || f === 'Nexus.apk').join('\n'))
