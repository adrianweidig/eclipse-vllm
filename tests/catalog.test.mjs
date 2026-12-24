import test from 'node:test'
import assert from 'node:assert/strict'
import { blankLibrary, blankProfile } from '../ui/state.mjs'
import {
  cardFor,
  describe,
  displayId,
  group,
  inferRole,
  localState,
  menuOptions,
  pinLayout,
  setCard,
  toggleDisplay,
} from '../ui/model-cards.mjs'
import { D, M } from '../ui/spark.mjs'
import { skyName, skyState } from '../ui/skyuse.mjs'
const t = (en) => en
const a = blankProfile('endpoint', 'east')
const b = blankProfile('ssh', 'west')
const lib = { ...blankLibrary('en'), profiles: [a, b], active: a.id }
test('Pinned displays track an exact ID even on a server with several models', () => {
  const edited = setCard(lib, {
    ...cardFor(lib, b.id),
    model: 'lab/inspect-2',
    alias: 'Reviewer',
    role: 'decision',
    pinned: true,
  })
  const report = { state: 'ready', models: ['lab/chat', 'lab/inspect-2'] }
  const d = describe(edited, b, report, t)
  assert.deepEqual([d.role, d.name, d.status], ['decision', 'Reviewer', 'Ready'])
  assert.equal(describe(edited, b, { state: 'ready', models: ['lab/chat'] }, t).status, 'Other ID')
  assert.equal(describe(edited, b, undefined, t).status, 'Unchecked')
  assert.equal(describe(edited, b, { state: 'offline', models: ['lab/inspect-2'] }, t).confirmed, false)
  assert.equal(describe(edited, a, report, t).id, 'lab/chat')
  assert.equal(
    describe(edited, b, { state: 'ready', models: ['lab/inspect-2'], error: 'host' }, t).confirmed,
    false,
  )
  assert.equal(pinLayout(edited).shown[0], b)
  assert.deepEqual(edited.profiles, lib.profiles)
  assert.equal(lib.cards, undefined)
})
test('Custom cards group by role and reject private paths as model IDs', () => {
  for (const id of ['../foo', 'a/b/c', 'https://key@host', '/etc/passwd', '<svg>', 'x?auth=foo', '..', null])
    assert.equal(displayId(id), false)
  for (const id of ['local-embed', 'lab/vision-v1', 'my_assistant']) assert.equal(displayId(id), true)
  assert.equal(group(inferRole('Cloudflare/clef-flash')), 'decision')
  assert.equal(group(inferRole('vllm-sr/d3-flash')), 'decision')
  assert.equal(inferRole('nvidia/Nemotron-Decision-8B'), 'decision')
  assert.equal(inferRole('example/qwen3-embedding-0.6b'), 'embedding')
  assert.equal(inferRole('example/unknown'), 'other')
  assert.equal(inferRole('Qwen/Qwen3-4B'), 'chat')
  assert.equal(skyName({ decision: { model: null } }, t), 'Vision model')
  assert.equal(skyState({ source: 'external', decision: { service: 'external' } }, t), 'External')
})
test('A profile without Decision and a clean engine exit do not look like a model error', () => {
  const report = {
    state: 'failed',
    variant: M,
    desired: 'on',
    settings: { with_decision: false },
    clean_exit: true,
  }
  assert.equal(localState(report, M, t), 'Stopped')
  assert.equal(localState(report, D, t), 'Off in profile')
  assert.equal(localState({ ...report, state: 'starting', waiting_for_vision: true }, M, t), 'Waiting')
  assert.equal(localState({ ...report, clean_exit: false }, M, t), 'Failed')
  assert.equal(
    localState({ ...report, settings: { with_decision: true }, state: 'ready', decision_ready: false }, D, t),
    'Unconfirmed',
  )
  assert.equal(localState({ ...report, state: 'ready', decision_ready: true }, D, t), 'Paired')
})
test('Display actions toggle only saved display preferences', () => {
  const custom = toggleDisplay(toggleDisplay(lib, 'visible:west'), 'fade:37')
  const options = menuOptions({ lib: custom, info: { monitor: 'demo' }, t, serviceReports: new Map() })
  assert.equal(options.transparency, 37)
  assert.ok(options.items.some(([id, , on]) => id === 'west' && on))
  assert.ok(!JSON.stringify(options).includes('127.0.0.1'))
  assert.equal(toggleDisplay(custom, 'visible:deleted'), custom)
  assert.equal(toggleDisplay(custom, 'fade:76'), custom)
  assert.equal(toggleDisplay(custom, 'stop'), custom)
  assert.equal(toggleDisplay(custom, 'visible:west').cards.length, 0)
  assert.equal(toggleDisplay(custom, 'visible:showLoad').showLoad, false)
  assert.equal(toggleDisplay(custom, 'compact').sparkBar.compact, false)
  assert.equal(custom.profiles, lib.profiles)
})
