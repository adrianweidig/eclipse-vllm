import test from 'node:test'
import assert from 'node:assert/strict'
import { blankProfile, blankLibrary, upsert, escape, localKind, canControl, barWidth } from '../ui/state.mjs'
test('separate connections, preferences and non-destructive updates', () => {
  const base = blankLibrary('de-DE')
  const original = blankProfile('ssh', '1')
  const lib = upsert(upsert(base, original), blankProfile('endpoint', '2'))
  assert.equal(lib.language, 'de')
  assert.equal(base.profiles.length, 0)
  assert.ok(barWidth(lib) > barWidth(base))
  assert.equal(upsert(lib, { ...original, name: 'New' }).profiles.length, 2)
  assert.equal(lib.profiles[0].name, original.name)
  assert.equal(localKind('macos'), null)
})
test('managed containers and explicitly linked services have controls even with their API down', () => {
  const remote = blankProfile('endpoint', '1')
  const p = { ...blankProfile('wsl', '2'), model: 'org/name' }
  assert.equal(canControl(remote, { state: 'ready', container: 'running' }), '')
  const linked = { ...remote, controller: 'ssh', service: 'vllm.service', serviceType: 'user' }
  assert.equal(canControl(linked, { state: 'offline', container: 'exited' }), 'start')
  assert.equal(canControl(linked, { state: 'offline', container: 'running', apiError: 'network' }), 'stop')
  assert.equal(canControl(linked, { state: 'ready', serviceError: 'permission' }), '')
  assert.equal(canControl(p, { state: 'ready', container: 'foreign' }), '')
  assert.equal(canControl(p, { state: 'offline', error: 'ssh' }), '')
  assert.equal(canControl(p, { state: 'offline', container: 'running' }), 'stop')
  assert.equal(canControl(p, { state: 'offline', docker: true }), 'start')
})
test('untrusted text is escaped', () => {
  assert.equal(escape('<img src="x">&'), '&lt;img src=&quot;x&quot;&gt;&amp;')
})
