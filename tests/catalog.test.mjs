import test from 'node:test'
import assert from 'node:assert/strict'
import { blankLibrary, blankProfile } from '../ui/state.mjs'
import {
  cardFor,
  catalog,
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
import { D, M, defaults } from '../ui/spark.mjs'
import { dashboard, editor, strip, access } from '../ui/spark-view.mjs'
import { C, decisionChip, decisionView, records, localTarget, readOptions } from '../ui/decisions.mjs'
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
function localCtx(decisions = {}) {
  const p = { ...blankProfile('spark', 'local'), sparkMode: 'supervisor' }
  const r = { state: 'off', desired: 'off', decision_ready: false, variant: M }
  return {
    p,
    r,
    report: r,
    t,
    v: D,
    x: defaults(D),
    device: {},
    mark: '',
    button: () => '',
    decisions,
    lib: { ...blankLibrary('en'), profiles: [p], active: p.id },
    serviceReports: new Map(),
  }
}
test('Both N1X choices use one class, common actions and one bar selector', () => {
  const ctx = localCtx({ clef: 'off' })
  const list = catalog(ctx)
  assert.equal(list.match(/class="catalogGroup decision"/g)?.length, 1)
  assert.equal(list.match(/class="decisionRow /g)?.length, 2)
  assert.equal(list.match(/data-act="decision-start"/g)?.length, 2)
  assert.match(list, /0 \/ 2 ready.*NVIDIA Nemotron Decision.*Clef Flash/s)
  assert.doesNotMatch(list, /data-act="skyuse"|>SkyUse</)
  assert.equal(strip(ctx).match(/class="linkedSlot decisionChip/g)?.length, 1)
  assert.match(dashboard(ctx), /Decision models.*NVIDIA Nemotron Decision.*Clef Flash/s)
  assert.doesNotMatch(editor(ctx), /SkyUse|Cloudflare/)
  assert.match(
    decisionView(ctx, C),
    /Text · Image · Motion facts.*SkyUse · Image \+ motion.*System One.*\/v1\/systemone/s,
  )
  assert.match(decisionView(ctx, D), /Text · Motion facts.*SkyUse · Motion.*\/v1\/decide/s)
  assert.doesNotMatch(decisionView(ctx, D), /SkyUse · Image/)
  assert.equal(decisionChip({ ...ctx, lib: toggleDisplay(ctx.lib, 'visible:decisions') }), '')
})
test('An unchecked N1X host is neither off nor ready and the only available choice opens by default', () => {
  const ctx = localCtx({ clef: 'ready' })
  ctx.lib = { ...ctx.lib, active: a.id, profiles: [...ctx.lib.profiles, a] }
  const states = () => records(ctx).map((m) => m.phase)
  assert.deepEqual(states(), ['unknown', 'ready'])
  assert.match(decisionView(ctx), /<h3>Clef Flash<\/h3>/)
  ctx.serviceReports.set(ctx.p.id, { state: 'ready', error: 'host', decision_ready: true })
  assert.deepEqual(states(), ['unknown', 'ready'])
  ctx.serviceReports.set(ctx.p.id, {
    state: 'ready',
    desired: 'off',
    ready: true,
    decision_ready: true,
    variant: D,
  })
  assert.deepEqual(states(), ['unknown', 'ready'])
  ctx.serviceReports.set(ctx.p.id, { state: 'failed', variant: D })
  assert.deepEqual(states(), ['failed', 'ready'])
})
test('Readiness alone never publishes a client binding and expired leases do not appear connected', () => {
  const d = { clef: 'ready', selected: C, active: null, expiresAt: 0 }
  const ctx = localCtx(d)
  Object.assign(ctx.r, { state: 'ready', desired: 'on', ready: true, decision_ready: true, variant: D })
  assert.equal(records(ctx).filter((m) => m.ready).length, 2)
  assert.ok(!records(ctx).some((m) => m.active))
  assert.doesNotMatch(decisionChip(ctx), /confirmed/)
  d.active = C
  d.expiresAt = Math.floor(Date.now() / 1000) + 45
  assert.deepEqual(
    records(ctx)
      .filter((m) => m.active)
      .map((m) => m.id),
    [C],
  )
  assert.match(decisionChip(ctx), /confirmed.*Clef Flash.*Ready · SkyUse \+ API/s)
  assert.match(decisionView(ctx, D), /decisionSummary connected.*Clef Flash.*NVIDIA Nemotron Decision/s)
  d.expiresAt -= 60
  assert.doesNotMatch(decisionChip(ctx), /confirmed/)
  d.expiresAt += 60
  d.selected = D
  assert.ok(!records(ctx).some((m) => m.active))
  d.active = D
  assert.match(decisionChip(ctx), /NVIDIA Nemotron Decision · Text · Motion facts/)
  d.active = null
  d.starting = true
  assert.match(decisionChip(ctx), /Loading/)
})
test('A pending selection overrides cached host readiness and offers a passive disconnect', () => {
  for (const id of [C, D]) {
    const d = { selected: id, active: null, reconnecting: true, issue: 'off', clef: 'ready' }
    const ctx = localCtx(d)
    Object.assign(ctx.r, { state: 'ready', desired: 'on', ready: true, decision_ready: true, variant: D })
    const item = records(ctx).find((m) => m.selected)
    assert.equal(item.phase, 'reconnecting')
    assert.ok(!item.ready && !item.active)
    assert.match(decisionChip(ctx), /Reconnecting/)
    assert.doesNotMatch(decisionChip(ctx), /confirmed/)
    assert.match(decisionView(ctx), /Sharing paused.*decision-disconnect/s)
    assert.doesNotMatch(decisionView(ctx), /decision-start|decision-use|decision-stop/)
    Object.assign(d, { active: id, expiresAt: Math.floor(Date.now() / 1000) + 45 })
    assert.doesNotMatch(decisionChip(ctx), /confirmed/)
    d.reconnecting = false
    assert.match(decisionChip(ctx), /confirmed/)
  }
})
test('The global N1X stop includes an owned Clef-only runtime, with or without a lease', () => {
  const ctx = localCtx({
    active: C,
    selected: C,
    started: true,
    clef: 'ready',
    expiresAt: Math.floor(Date.now() / 1000) + 45,
  })
  assert.match(dashboard(ctx), /spState ok.*Ready.*<h2>Clef Flash<\/h2>/s)
  assert.doesNotMatch(strip(ctx), /data-act="sp-stop"[^>]*disabled/)
  ctx.decisions = { clefOwned: true, clef: 'ready' }
  assert.match(dashboard(ctx), /spState ok.*Ready.*<h2>Clef Flash<\/h2>/s)
  assert.doesNotMatch(strip(ctx), /data-act="sp-stop"[^>]*disabled/)
  ctx.decisions = { clef: 'ready' }
  assert.doesNotMatch(decisionView(ctx, C), /data-act="decision-stop"/)
  assert.match(strip(ctx), /data-act="sp-stop"[^>]*disabled/)
})
test('The same loopback model saved as an API does not duplicate the built-in card or pin', () => {
  const ctx = localCtx({ clef: 'off' })
  const p = { ...a, url: 'http://127.0.0.1:8101/v1' }
  ctx.lib = setCard(
    { ...ctx.lib, profiles: [...ctx.lib.profiles, p] },
    { profile: p.id, model: 'Cloudflare/clef-flash', role: 'vision', alias: 'Example', pinned: true },
  )
  assert.match(catalog(ctx), /0 \/ 2 ready/)
  assert.equal(pinLayout(ctx.lib).shown.length, 0)
  p.url = 'http://127.0.0.1:8102/v1'
  assert.match(catalog(ctx), /0 \/ 3 ready/)
  assert.equal(pinLayout(ctx.lib).shown.length, 1)
})
test('A custom local API supplies its own protocol and inputs without requiring an N1X', () => {
  const p = { ...a, url: 'http://127.0.0.1:9311/v1' }
  const card = {
    ...cardFor(lib, p.id),
    role: 'decision',
    model: 'lab/picker',
    alias: 'Pick <one>',
    decision: { protocol: 'systemone', image: true, motion: false, authenticated: true },
  }
  const library = setCard({ ...lib, profiles: [p] }, card)
  const ctx = {
    t,
    lib: library,
    button: () => '',
    serviceReports: new Map(),
    report: { state: 'ready', models: ['lab/other'] },
  }
  const [record] = records(ctx)
  const apiView = access({
    ...localCtx(),
    lib: { ...library, profiles: [...library.profiles, localCtx().p] },
    decisions: { active: p.id, selected: p.id, expiresAt: Math.floor(Date.now() / 1000) + 45 },
  })
  assert.doesNotMatch(apiView, /Pick <one>/)
  assert.match(apiView, /Pick &lt;one&gt;/)
  assert.equal(record.phase, 'other')
  assert.equal(record.control, false)
  assert.equal(record.origin, 'http://127.0.0.1:9311')
  assert.equal(record.inputs, 'Text · Image')
  assert.match(decisionView(ctx), /Pick &lt;one&gt;.*SKYUSE_TRUSTED_DECISION.*9311\|lab\/picker\|systemone/s)
  assert.doesNotMatch(decisionView(ctx), /NVIDIA|Clef|decision-start|<one>|decision-stop/)
  ctx.report.models.push('lab/picker')
  assert.match(catalog(ctx), /1 \/ 1 ready.*decision-use/s)
  assert.equal(catalog(ctx).match(/data-model=/g)?.length, 1)
  ctx.decisions = { selected: p.id, reconnecting: true }
  assert.match(catalog(ctx), /0 \/ 1 ready.*Reconnecting.*decision-disconnect/s)
  assert.doesNotMatch(decisionView(ctx), /decision-start|decision-use|decision-stop/)
  ctx.decisions = null
  for (const url of [
    'http://localhost:9000',
    'http://127.0.0.1:999',
    'http://127.0.0.1:9100/x',
    'https://example.test/',
    'http://127.0.0.1:8110?key=abc',
    'http://127.0.0.1:06543',
  ])
    assert.equal(localTarget(library, { ...p, url }, card), '')
  assert.equal(localTarget(library, { ...p, kind: 'ssh' }, card), '')
  assert.equal(localTarget(library, p, { ...card, model: '' }), '')
  assert.equal(localTarget(library, p, { ...card, decision: undefined }), '')
  assert.equal(localTarget(localCtx().lib, { ...p, url: 'http://127.0.0.1:8101' }, card), '')
  const form = new Map([
    ['role', 'decision'],
    ['decisionProtocol', 'decide'],
    ['decisionImage', 'on'],
    ['decisionMotion', 'on'],
  ])
  assert.deepEqual(readOptions(form), {
    decision: { protocol: 'decide', image: false, motion: true, authenticated: false },
  })
  form.set('role', 'chat')
  assert.deepEqual(readOptions(form), {})
})
test('Ordinary vLLM profiles require neither an N1X machine nor an installed companion', () => {
  for (const kind of ['endpoint', 'ssh', 'wsl', 'linux']) {
    const p = blankProfile(kind, kind)
    const library = setCard(
      { ...lib, profiles: [p], active: p.id },
      {
        ...cardFor(lib, p.id),
        role: 'vision',
        alias: 'Atlas',
        model: 'lab/eye',
      },
    )
    const ctx = {
      t,
      lib: library,
      report: { state: 'ready', models: ['lab/eye'] },
      button: () => '',
      serviceReports: new Map(),
    }
    const html = catalog(ctx)
    assert.match(html, /Decision.*1 \/ 1 ready.*Atlas/s)
    assert.doesNotMatch(html, /Qwen|Mistral|NVIDIA|Clef|SkyUse|ASUS|motion|N1X/i)
    assert.equal(decisionChip(ctx), '')
  }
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
