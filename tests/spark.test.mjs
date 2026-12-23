import test from 'node:test'
import assert from 'node:assert/strict'
import { blankLibrary, blankProfile, canControl } from '../ui/state.mjs'
import {
  Q,
  M,
  D,
  LONG,
  SHORT,
  adjust,
  changed,
  defaults,
  estimate,
  importBar,
  memory,
  needsFiles,
  optional,
  variantFor,
  saved,
  stripWidth,
} from '../ui/spark.mjs'

test('one Qwen entry, memory-aware 1M transition and retained SSD choice', () => {
  const report = {
    variant: M,
    qwen_variant: SHORT,
    model_options: { [SHORT]: { ssd_offload: true, with_decision: true } },
  }
  const cfg = saved(report, variantFor(Q, report))
  assert.equal(cfg.context_window, 262144)
  assert.equal(cfg.mtp, 3)
  const [v, opts] = adjust(SHORT, cfg, 'context_window', 1048576)
  assert.equal(v, LONG)
  assert.equal(opts.mtp, 1)
  assert.equal(opts.ssd_offload, true)
  assert.equal(opts.with_decision, true)
  assert.equal(estimate(v, opts).budget, 56.5)
  assert.equal(estimate(SHORT, cfg).budget, 50.5)
  assert.equal(adjust(v, opts, 'context_window', 8192)[0], SHORT)
  assert.equal(variantFor(Q, { variant: LONG }), LONG)
})

test('the paired engine and occupied KV count once, shared memory overlaps RAM', () => {
  const values = { ...defaults(M), ssd_offload: true, vision: false, with_decision: true }
  const paired = estimate(M, values)
  assert.equal(paired.budget, 71)
  assert.equal(paired.shared, 3)
  assert.ok(paired.kv > 1.7 && paired.kv < 1.8)
  assert.equal(estimate(D, defaults(D)).budget, 8.5)
  const device = { ram_bytes: 54, gpu_segments: { shared_bytes: 27, dedicated_bytes: 72 } }
  assert.deepEqual(memory(null, device).ram, [undefined, 54])
  assert.equal(estimate(SHORT, { ...defaults(SHORT), max_num_seqs: 1, context_window: 8192 }).budget, 52)
  assert.equal(changed(values, { ...values, reasoning_effort: 'max' }, true), false)
  assert.equal(changed(values, { ...values, ssd_offload: false }, true), true)
  assert.ok(needsFiles({ prepared: { [M]: true } }, M, values))
  assert.ok(!needsFiles({ prepared: { [M]: true, [D]: true } }, M, values))
})

test('opt-in import only copies display preferences and profiles stay isolated', () => {
  const lib = blankLibrary('de-DE')
  const profile = blankProfile('spark', '1')
  assert.equal(canControl(profile, { state: 'ready', container: 'running' }), '')
  assert.equal(profile.sparkMode, 'standalone')
  assert.ok(!Object.hasOwn(blankProfile('ssh', '2'), 'sparkMode'))
  const prev = {
    position: 0.2,
    pinned: true,
    screen: 'old',
    transparency: 71,
    compact: true,
    minimized: true,
    hidden: ['shared', 'unknown'],
    privateField: 'only-here',
  }
  const imported = importBar(lib, prev, [{ key: 'monitor', legacyKey: 'old' }])
  assert.equal(imported.monitor, 'monitor')
  assert.equal(imported.sparkBar.transparency, 71)
  assert.deepEqual(imported.sparkBar.hidden, ['shared'])
  assert.ok(!JSON.stringify(imported).includes('only-here'))
  assert.ok(stripWidth(imported) < stripWidth(lib))
  imported.sparkBar.hidden = optional
  assert.equal(stripWidth(imported), 350)
})
