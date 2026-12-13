import { spawnSync } from 'node:child_process'
import { copyFileSync, existsSync, mkdirSync } from 'node:fs'
import { homedir } from 'node:os'
import { resolve } from 'node:path'
import { fileURLToPath } from 'node:url'

const root = fileURLToPath(new URL('../../', import.meta.url))
const rustupCargo = resolve(homedir(), '.cargo', 'bin', 'cargo')
const cargo = process.env.CARGO ?? (existsSync(rustupCargo) ? rustupCargo : 'cargo')
const targetDir = resolve(root, 'target')
const build = spawnSync(cargo, [
  'build', '--locked', '--release', '--target', 'wasm32-unknown-unknown',
  '--target-dir', targetDir, '-p', 'recall-wasm',
], {
  cwd: root, stdio: 'inherit',
  env: { ...process.env, CARGO_TARGET_WASM32_UNKNOWN_UNKNOWN_RUSTFLAGS: '--cfg getrandom_backend="unsupported"' },
})
if (build.error) throw build.error
if (build.status !== 0) process.exit(build.status ?? 1)

const publicDir = resolve(root, 'web', 'public')
mkdirSync(publicDir, { recursive: true })
copyFileSync(
  resolve(targetDir, 'wasm32-unknown-unknown', 'release', 'recall_wasm.wasm'),
  resolve(publicDir, 'recall-scheduler.wasm'),
)
