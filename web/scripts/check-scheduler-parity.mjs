import assert from 'node:assert/strict'
import { execFileSync } from 'node:child_process'
import { existsSync, readFileSync } from 'node:fs'
import { homedir } from 'node:os'
import { resolve } from 'node:path'
import { fileURLToPath } from 'node:url'

const root = fileURLToPath(new URL('../../', import.meta.url))
const rustupCargo = resolve(homedir(), '.cargo', 'bin', 'cargo')
const cargo = process.env.CARGO ?? (existsSync(rustupCargo) ? rustupCargo : 'cargo')
const [weights, ...vectors] = execFileSync(cargo, ['run', '--locked', '--quiet', '-p', 'recall-scheduler', '--example', 'parity_vectors'], {
  cwd: root, encoding: 'utf8',
}).trim().split('\n')
const { instance } = await WebAssembly.instantiate(readFileSync(new URL('../public/recall-scheduler.wasm', import.meta.url)))
const { memory, parameter_buffer, review_value_at_target, review_value_with_parameters } = instance.exports
new Float32Array(memory.buffer, parameter_buffer(), 21).set(weights.split(' ').map(Number))

for (const [index, line] of vectors.entries()) {
  const [model, stability, difficulty, lastReview, now, grade, target, due, newStability, newDifficulty] = line.split(' ').map(Number)
  const review = model === 0 ? review_value_at_target : review_value_with_parameters
  assert.deepEqual(
    [0, 1, 2].map(field => review(stability, difficulty, lastReview, now, grade, field, target)),
    [due, Math.fround(newStability), Math.fround(newDifficulty)],
    'Native and WASM results differ on case ' + (index + 1),
  )
  if (model === 0 && target === 90) {
    assert.deepEqual(
      [0, 1, 2].map(field => instance.exports.review_value(stability, difficulty, lastReview, now, grade, field)),
      [due, Math.fround(newStability), Math.fround(newDifficulty)],
      'The legacy WASM entry point should use 90%.',
    )
  }
}
console.log(vectors.length + ' native and WASM vectors matched exactly.')
