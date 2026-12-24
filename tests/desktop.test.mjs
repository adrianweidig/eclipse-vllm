import { test } from 'node:test'
import assert from 'node:assert/strict'
import { mergeConnections } from '../ui/connections.mjs'
import { skyChip, skyView } from '../ui/skyuse.mjs'
import { stripWidth } from '../ui/spark.mjs'
import { updateView } from '../ui/updates.mjs'
import { blankLibrary } from '../ui/state.mjs'
import { createDesktopTools } from '../ui/desktop-tools.mjs'

test('SkyUse changes resize the strip passively and leave editing and visibility alone', async () => {
  const lib = { ...blankLibrary('de'), active: 'n1x', profiles: [{ id: 'n1x', kind: 'spark' }] }
  const state = { lib, env: { os: 'windows' }, view: 'bar', info: { visible: false } }
  let sky = { source: 'managed' },
    refresh = 0
  const layout = []
  const tools = createDesktopTools({
    snapshot: () => state,
    invoke: async (cmd) => {
      assert.equal(cmd, 'skyuse_status')
      return sky
    },
    place: (...args) => layout.push(args),
    refreshView: () => refresh++,
  })
  await tools.checkSky()
  assert.deepEqual(layout, [[false, true]])
  assert.equal(refresh, 1)
  sky = null
  state.view = 'models'
  await tools.checkSky()
  assert.equal(refresh, 1)
  lib.sparkBar.hidden = ['skyuse']
  state.view = 'bar'
  sky = { source: 'external' }
  await tools.checkSky()
  assert.equal(layout.length, 1)
  assert.equal(tools.sky.source, 'external')
})

const t = (en) => en
const noop = () => ''

test('A pending initial probe must not delay the first on-demand transition', async (ctx) => {
  ctx.mock.timers.enable({ apis: ['Date', 'setInterval', 'setTimeout'], now: 1 })
  const lib = { ...blankLibrary('de'), active: 'local', profiles: [{ id: 'local', kind: 'spark' }] }
  const state = { lib, env: { os: 'windows' }, view: 'bar', info: { visible: true } }
  let probes = 0
  const tools = createDesktopTools({
    snapshot: () => state,
    place: noop,
    refreshView: noop,
    invoke: async (method) => {
      assert.equal(method, 'skyuse_status')
      return { source: 'managed', decision: { service: ++probes === 1 ? 'ready' : 'unreachable' } }
    },
  })
  const pending = tools.checkSky()
  tools.watch()
  await pending
  ctx.mock.timers.tick(4999)
  assert.equal(probes, 1)
  ctx.mock.timers.tick(1)
  await Promise.resolve()
  assert.equal(tools.sky.decision.service, 'unreachable')
  assert.equal(probes, 2)
  state.info.visible = false
  ctx.mock.timers.tick(29000)
  assert.equal(probes, 2)
  state.info.visible = true
  ctx.mock.timers.tick(1000)
  assert.equal(probes, 3)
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

test('SkyUse separates verified serving from an on-demand profile, aliases and external endpoints', () => {
  const s = {
    enabled: true,
    onDemand: true,
    source: 'managed',
    schedule: { parallel: 8, limit: 16, stagger: 50, target: 780 },
    decision: { model: 'Cloudflare/clef-flash', protocol: 'systemone', service: 'ready' },
  }
  assert.match(skyChip(s, t), /confirmed.*SkyUse/s)
  assert.match(skyView(s, t, noop), /8 \/ 16.*780 ms/s)
  s.decision.service = 'timeout'
  assert.match(skyChip(s, t), /On demand/)
  assert.doesNotMatch(skyChip(s, t), /skyChip confirmed/)
  s.decision.service = 'different'
  assert.match(skyChip(s, t), /Other ID/)
  s.decision = { model: null, service: 'external', protocol: 'openai' }
  s.source = 'external'
  s.onDemand = false
  assert.match(skyView(s, t, noop), /Custom model.*External endpoint.*Not probed.*Unconfirmed/s)
  s.decision = { model: '<b>sample</b>', service: 'ready' }
  s.enabled = false
  assert.doesNotMatch(skyView(s, t, noop), /<b>sample|skyTag confirmed/)
  assert.match(skyChip(s, t), /Events only/)
  assert.equal(skyChip(null, t), '')
  const lib = blankLibrary('de')
  const before = stripWidth(lib)
  assert.ok(stripWidth(lib, s) > before)
  lib.sparkBar.hidden = ['skyuse']
  assert.equal(stripWidth(lib, s), before)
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
