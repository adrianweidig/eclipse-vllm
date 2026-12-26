import { test } from 'node:test'
import assert from 'node:assert/strict'
import { mergeConnections } from '../ui/connections.mjs'
import { stripWidth } from '../ui/spark.mjs'
import { updateView } from '../ui/updates.mjs'
import { blankLibrary } from '../ui/state.mjs'
import { createDesktopTools } from '../ui/desktop-tools.mjs'

const t = (en) => en
const noop = () => ''
function stateForTest() {
  const lib = { ...blankLibrary('de'), active: 'local', profiles: [{ id: 'local', kind: 'spark' }] }
  return { lib, env: { os: 'windows' }, view: 'bar', info: { visible: true } }
}

test('A status read cannot overwrite a completed decision switch', async () => {
  const state = stateForTest()
  let resolveStatus
  const actions = []
  const tools = createDesktopTools({
    snapshot: () => state,
    refreshView: noop,
    invoke: async (method, { request }) => {
      assert.equal(method, 'decision_operation')
      actions.push(request.operation)
      if (request.operation === 'status')
        return new Promise((resolve) => {
          resolveStatus = resolve
        })
      return { selected: 'second', active: 'second', expiresAt: 123 }
    },
  })
  const pending = tools.checkDecision()
  await tools.changeDecision({ operation: 'use', id: 'second' })
  resolveStatus({ selected: 'first', active: 'first' })
  await pending
  assert.deepEqual(actions, ['status', 'use'])
  assert.equal(tools.decisions.active, 'second')
  assert.equal(tools.decisions.busy, false)
  state.lib.profiles = []
  await tools.checkDecision()
  assert.equal(tools.decisions.active, undefined)
  assert.deepEqual(actions, ['status', 'use'])
})

test('Editing the model on the same profile invalidates a delayed status read', async () => {
  const state = stateForTest()
  let complete
  const tools = createDesktopTools({
    snapshot: () => state,
    refreshView: noop,
    invoke: () =>
      new Promise((resolve) => {
        complete = resolve
      }),
  })
  const pending = tools.checkDecision()
  await tools.checkDecision(true)
  complete({ selected: 'local', active: 'local', expiresAt: Math.floor(Date.now() / 1000) + 45 })
  await pending
  assert.equal(tools.decisions.active, undefined)
})
test('Background checks are passive, quicker while loading, and throttled while hidden', async (ctx) => {
  ctx.mock.timers.enable({ apis: ['Date', 'setInterval', 'setTimeout'], now: 1 })
  const state = stateForTest()
  let probes = 0
  const tools = createDesktopTools({
    snapshot: () => state,
    refreshView: noop,
    invoke: async (method, { request }) => {
      assert.equal(method, 'decision_operation')
      assert.equal(request.operation, 'status')
      return { starting: ++probes === 2 }
    },
  })
  await tools.checkDecision()
  tools.watch()
  ctx.mock.timers.tick(5999)
  assert.equal(probes, 1)
  ctx.mock.timers.tick(1)
  await Promise.resolve()
  assert.equal(probes, 2)
  ctx.mock.timers.tick(3000)
  await Promise.resolve()
  assert.equal(probes, 3)
  state.info.visible = false
  ctx.mock.timers.tick(29000)
  assert.equal(probes, 3)
  ctx.mock.timers.tick(1000)
  assert.equal(probes, 4)
})

const api = { id: 'api', name: 'Lab', kind: 'endpoint', url: 'https://gpu.example.org/v1' }
const host = { id: 'dgx', kind: 'ssh', target: 'spark-lab', port: 8100 }

test('AI imports append without replacing profiles, changing the active ID or mutating preferences', () => {
  const lib = {
    ...blankLibrary('de'),
    active: 'api',
    monitor: 'Display 2',
    pinned: true,
    position: 0.673,
    bar: true,
    profiles: [api, host, { id: 'pc', kind: 'spark', sparkMode: 'supervisor' }],
  }
  lib.sparkBar.hidden = ['vram', 'skyuse']
  const before = structuredClone(lib)
  const next = { ...host, port: 8101, id: 'other' }
  const { skipped, additions, library } = mergeConnections(lib, [
    { ...api, id: 'proposal', url: 'https://GPU.example.org:443/', name: 'Changed', controller: 'ssh' },
    { ...host, id: 'collision', target: 'SPARK-LAB' },
    { id: 'local', kind: 'spark', sparkMode: 'standalone' },
    next,
  ])
  assert.equal(skipped, 3)
  assert.deepEqual(additions, [next])
  assert.deepEqual(library, { ...before, profiles: [...before.profiles, next] })
  assert.deepEqual(lib, before)
  assert.equal(mergeConnections(blankLibrary('de'), [api, host]).library.active, api.id)
})

test('AI imports protect the profile limit and existing session IDs', () => {
  const lib = { ...blankLibrary('en'), profiles: [api], active: api.id }
  assert.throws(() => mergeConnections(lib, [{ ...host, id: api.id }]), /discovery_invalid/)
  assert.throws(() => mergeConnections(lib, Array(9).fill(host)), /discovery_invalid/)
  const full = {
    ...lib,
    profiles: Array.from({ length: 32 }, (_, port) => ({ ...host, id: String(port), port: 9000 + port })),
  }
  assert.throws(() => mergeConnections(full, [api]), /discovery_limit/)
  assert.equal(mergeConnections(full, [full.profiles[3]]).skipped, 1)
})

test('One optional decision slot controls strip width independently of chat', () => {
  const { lib } = stateForTest()
  const width = stripWidth(lib)
  lib.sparkBar.hidden = ['decisions']
  assert.ok(stripWidth(lib) < width)
})

test('Only staged releases offer installation and the update panel never prints system errors', () => {
  const draw = (updates) =>
    updateView({
      t,
      env: { version: '0.3.0' },
      button: (act) => act,
      notice: noop,
      updates: { mode: 'automatic', supported: true, ...updates },
    })
  assert.doesNotMatch(draw({ available: '0.4.0' }), /update-apply/)
  assert.match(draw({ available: '0.4.0' }), /update-download/)
  assert.match(draw({ staged: '0.4.0' }), /update-apply/)
  assert.doesNotMatch(draw({ error: 'example private error message' }), /private error/)
  assert.match(draw({ error: 'update_signature' }), /Signature check failed/)
})

test('Client updates require a managed installation, preserve privacy and wait for idle', () => {
  const draw = (skyuse, channel = 'skyuse') =>
    updateView({
      t,
      env: { version: '0.5.0' },
      button: (act, _title, _ico, _style, attrs) => `[${act} ${attrs}]`,
      notice: (message) => message,
      updates: { mode: 'manual', supported: true, staged: '0.5.1' },
      skyuse,
      channel,
    })
  const client = { managed: true, current: '4.4.0', auto: true, available: true, latest: '4.5.0' }
  assert.doesNotMatch(draw(null), /SkyUse|select-updater|companion-/)
  assert.doesNotMatch(draw({ ...client, managed: false }), /companion-/)
  assert.match(draw(client), /companion-apply \]/)
  assert.match(draw({ ...client, blocked: true }), /companion-apply disabled/)
  assert.match(draw({ ...client, blocked: true }, 'eclipse'), /update-apply disabled/)
  assert.doesNotMatch(draw({ ...client, error: 'private details' }), /private details/)
  assert.doesNotMatch(draw(client), /update-policy|update-apply|update-download/)
})
