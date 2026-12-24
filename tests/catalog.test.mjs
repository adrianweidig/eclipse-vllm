import test from 'node:test'
import assert from 'node:assert/strict'
import { blankLibrary, blankProfile } from '../ui/state.mjs'
import {
  barSky,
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
import { dashboard, editor, strip } from '../ui/spark-view.mjs'
import { currentLinks, skyCard, skyName, skyState, skyView } from '../ui/skyuse.mjs'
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
test('A SkyUse motion binding annotates one supervisor card without asserting readiness', () => {
  const p = { ...blankProfile('spark', 'local'), sparkMode: 'supervisor' }
  const r = { state: 'stopped', desired: 'off', decision_ready: false, variant: M }
  const sky = {
    motionUsesDecision: true,
    enabled: true,
    onDemand: true,
    decision: { model: 'Cloudflare/clef-flash', service: 'timeout', protocol: 'systemone' },
  }
  const ctx = {
    p,
    r,
    sky,
    report: r,
    t,
    v: D,
    x: defaults(D),
    device: {},
    mark: '',
    button: () => '',
    lib: { ...blankLibrary('en'), profiles: [p], active: p.id },
    serviceReports: new Map(),
  }
  const list = catalog(ctx)
  assert.equal(list.match(/<strong>NVIDIA Decision<\/strong>/g)?.length, 1)
  assert.match(list, /Text ranking · SkyUse motion.*Stopped.*Clef Flash.*On demand/s)
  assert.doesNotMatch(list, /catalogRow verified|>Ready</)
  assert.match(strip(ctx), /NVIDIA Decision · Stopped · SkyUse motion profile configured/)
  assert.match(dashboard(ctx), /Text ranking · SkyUse motion/)
  assert.match(editor(ctx), /motion data through this same service/)
  sky.decision.service = 'ready'
  assert.match(strip(ctx), /NVIDIA Decision · Stopped/)
  sky.decision.service = 'timeout'
  Object.assign(r, { state: 'ready', desired: 'on', ready: true, decision_ready: true })
  assert.match(catalog(ctx), /SkyUse motion.*Paired.*Clef Flash.*On demand/s)
  assert.match(strip({ ...ctx, t: (_, de) => de }), /Parallel · SkyUse-Bewegungsprofil eingerichtet/)
  p.sparkMode = 'standalone'
  assert.doesNotMatch(catalog(ctx) + strip(ctx) + editor(ctx), /motion/i)
  p.sparkMode = 'supervisor'
  delete sky.motionUsesDecision
  assert.doesNotMatch(catalog(ctx) + strip(ctx) + editor(ctx), /motion/i)
})
test('A shared local model has one card for vision and motion with independent readiness', () => {
  const p = { ...a, url: 'http://127.0.0.1:8801/v1' }
  const base = { ...lib, profiles: [p] }
  const track = { ...cardFor(base, p.id), model: 'lab/choice' }
  const library = setCard(base, track)
  const sky = {
    motionOnVision: true,
    motionProfiles: [p.id],
    source: 'managed',
    enabled: true,
    onDemand: true,
    schedule: { parallel: 4, limit: 16, stagger: 100, target: 650 },
    decision: { model: null, protocol: 'systemone', service: 'timeout' },
  }
  const report = { state: 'ready', models: ['lab/other'] }
  const ctx = { t, lib: library, report, sky, button: (key) => key, serviceReports: new Map() }
  assert.equal(barSky(library, sky), null)
  assert.equal(describe(library, p, report, t, sky).role, 'vision')
  assert.equal(describe(library, p, report, t, sky).confirmed, false)
  assert.match(catalog(ctx), /0 \/ 1 ready.*SkyUse \(vision \+ text\).*Other ID/s)
  assert.match(skyCard(sky, t), /Vision \+ text.*On demand/s)
  assert.match(skyView(sky, t, ctx.button), /text describing motion/)
  report.models = ['lab/choice']
  const result = catalog(ctx)
  assert.equal(result.match(/class="catalogRow /g)?.length, 1)
  assert.match(result, /1 \/ 1 ready/)
  assert.equal(describe(setCard(base, { ...track, role: 'chat' }), p, report, t, sky).role, 'chat')
  const stale = currentLinks(sky, library, setCard(base, { ...track, model: 'lab/other' }))
  assert.deepEqual(stale.motionProfiles, [])
  assert.equal(barSky(library, stale), stale)
  const changed = { ...library, profiles: [{ ...p, url: 'http://127.0.0.1:8802' }] }
  assert.deepEqual(currentLinks(sky, library, changed).motionProfiles, [])
  assert.equal(barSky({ ...library, active: 'west', profiles: [p, b] }, sky), sky)
  assert.equal(
    barSky(setCard({ ...library, active: 'west', profiles: [p, b] }, { ...track, pinned: true }), sky),
    null,
  )
  const separate = { ...sky, motionOnVision: false }
  assert.equal(describe(library, p, report, t, separate).role, 'decision')
  assert.equal(barSky(library, separate), separate)
  assert.doesNotMatch(skyCard(separate, t), /Vision \+ text/)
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
    assert.equal(barSky(library, null), null)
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
