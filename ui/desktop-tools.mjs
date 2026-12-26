// Optional desktop integrations. Never replace a live editing form on a timer.
import { mergeConnections } from './connections.mjs'
import { hasChooser } from './decisions.mjs'

export function createDesktopTools({
  invoke,
  t,
  snapshot,
  render,
  choose,
  save,
  installProfiles,
  explain,
  refreshView,
}) {
  const flow = { description: '', id: null, result: null, error: '', starting: false }
  let decisions = {},
    lastDecision = 0,
    readingDecision = false,
    changingDecision = false,
    revision = 0
  let readingReply = false
  let updates = { mode: 'manual', supported: false }
  let skyuse = null,
    readingClient = false,
    channel = 'eclipse'

  function badge() {
    document.documentElement.classList.toggle(
      'hasUpdate',
      Boolean(updates.available || updates.staged || skyuse?.available),
    )
  }
  function selectUpdater(value) {
    channel = value === 'skyuse' && skyuse ? 'skyuse' : 'eclipse'
    render()
    if (channel === 'skyuse') void companion('status')
  }
  async function companion(operation) {
    const quiet = operation === 'status'
    if (snapshot().env.os !== 'windows' || skyuse?.working || (quiet && readingClient)) return
    if (!quiet && !skyuse?.managed) return
    if (operation === 'apply') {
      if (!skyuse.available || skyuse.blocked || skyuse.busy || updates.installing) return
      if (
        !(await choose(
          t('Update SkyUse?', 'SkyUse aktualisieren?'),
          t(
            'SkyUse checks its latest stable release and waits for active sessions to finish. Eclipse stays open.',
            'SkyUse prüft die aktuelle stabile Version und wartet auf das Ende aktiver Sitzungen. Eclipse bleibt geöffnet.',
          ),
          t('Update SkyUse', 'SkyUse aktualisieren'),
        ))
      )
        return
      if (skyuse?.working || !skyuse?.available || skyuse.blocked || skyuse.busy) return
    }
    const previous = JSON.stringify(skyuse)
    if (quiet) readingClient = true
    else {
      skyuse = { ...skyuse, working: operation, error: null }
      if (snapshot().view === 'updates') render()
    }
    const request = skyuse
    try {
      const next = await invoke('companion_update', { operation })
      if (request !== skyuse) return
      // The client's manual check is intentionally read-only. Keep its newer
      // result until the managed worker has its own receipt for this version.
      if (
        next?.managed &&
        request?.current === next.current &&
        request.checkedAt > (next.checkedAt || 0) &&
        (quiet || operation === 'enable' || operation === 'disable')
      ) {
        skyuse = { ...request, auto: next.auto, blocked: next.blocked, busy: Boolean(next.busy) }
        delete skyuse.working
      } else skyuse = next || null
      if (!skyuse) channel = 'eclipse'
    } catch (error) {
      if (!quiet && request === skyuse) skyuse = { ...request, working: false, error: String(error) }
    } finally {
      if (quiet) readingClient = false
      if (previous !== JSON.stringify(skyuse) || !quiet) {
        badge()
        if (snapshot().view === 'updates') render()
      }
    }
  }
  function applyDecision(next) {
    const before = decisions
    decisions = next || {}
    if (JSON.stringify(before) !== JSON.stringify(decisions)) refreshView()
  }
  async function checkDecision(invalidate = false) {
    // A profile may keep its UUID while its model, URL or protocol changes.
    // Invalidate any earlier read before interpreting that UUID again.
    if (invalidate) {
      revision++
      lastDecision = 0
      applyDecision({})
    }
    if (readingDecision || changingDecision) return
    if (!hasChooser(snapshot().lib)) {
      if (decisions.selected) applyDecision({})
      return
    }
    const before = revision
    lastDecision = Date.now()
    readingDecision = true
    try {
      const result = await invoke('decision_operation', { request: { operation: 'status' } })
      if (before === revision) applyDecision(result)
    } catch (e) {
      if (before === revision && String(e) !== 'decision_busy') applyDecision({ issue: 'unavailable' })
    } finally {
      readingDecision = false
    }
  }
  async function changeDecision(request) {
    if (changingDecision) throw 'decision_busy'
    revision++
    changingDecision = true
    refreshView()
    try {
      const result = await invoke('decision_operation', { request })
      applyDecision(result)
    } finally {
      changingDecision = false
      refreshView()
      await checkDecision()
    }
  }

  async function update(operation, mode) {
    if (updates.working) return
    if (operation === 'background' && (!updates.supported || updates.mode === 'manual')) return
    if (operation === 'apply') {
      if (!updates.staged || snapshot().working || flow.id || flow.starting) return
      if (
        !(await choose(
          t('Install Eclipse now?', 'Eclipse jetzt aktualisieren?'),
          t(
            'The desktop app will reopen. Unsaved input may be lost. Models and saved profiles stay in place.',
            'Die App öffnet sich anschließend neu. Ungespeicherte Eingaben können verloren gehen. Modelle und gespeicherte Profile bleiben erhalten.',
          ),
          t('Install', 'Installieren'),
        ))
      )
        return
    }
    if (operation === 'policy' && mode === updates.mode) return
    updates.working = true
    if (snapshot().view === 'updates') render()
    try {
      const data = await invoke('app_update', { operation, mode: mode || null })
      if (!data) throw 'update_platform'
      updates = { ...data, checked: ['check', 'background', 'download'].includes(operation) }
    } catch (error) {
      if (['startup', 'apply', 'policy'].includes(operation)) {
        // Read settings again after discarding damaged cache entries. Never
        // apply an update twice and never silently opt a user into checks.
        try {
          const current = await invoke('app_update', { operation: 'status', mode: null })
          if (current) updates = current
        } catch {}
      }
      updates.error = String(error)
    } finally {
      updates.working = false
      badge()
      if (snapshot().view === 'updates') render()
    }
    if (operation === 'policy' && mode !== 'manual') void update('background')
  }

  function discoveryError(code) {
    return (
      {
        discovery_invalid: t(
          'Check the result in the terminal. Only the documented connection fields are accepted.',
          'Ergebnis im Terminal prüfen. Nur die beschriebenen Verbindungsfelder sind erlaubt.',
        ),
        discovery_limit: t(
          'The library can hold up to 32 profiles.',
          'Die Sammlung kann bis zu 32 Profile enthalten.',
        ),
        discovery_duplicate: t(
          'The proposal contains duplicate connections.',
          'Der Vorschlag enthält doppelte Verbindungen.',
        ),
      }[code] || explain(code)
    )
  }
  async function readReply() {
    if (!flow.id || flow.result || readingReply) return
    const id = flow.id
    readingReply = true
    try {
      const data = await invoke('read_discovery', { id })
      if (id !== flow.id || !data) return
      mergeConnections(snapshot().lib, data)
      flow.result = data
      flow.error = ''
      if (snapshot().view === 'assisted') render()
    } catch (e) {
      if (id !== flow.id) return
      const msg = discoveryError(String(e))
      if (flow.error !== msg) {
        flow.error = msg
        if (snapshot().view === 'assisted') render()
      }
    } finally {
      readingReply = false
    }
  }
  async function finish() {
    if (flow.id) await invoke('end_discovery', { id: flow.id })
    Object.assign(flow, { id: null, result: null, description: '', error: '', starting: false })
  }
  async function launch(agent) {
    if (flow.id || flow.starting || !snapshot().signedIn) return
    if (
      !(await choose(
        t('Open an interactive terminal?', 'Interaktives Terminal öffnen?'),
        t(
          'The CLI receives only your description and the setup instructions from Eclipse. Approve access to the intended host in the terminal.',
          'Eclipse übergibt der CLI nur deine Beschreibung und die Einrichtungsanleitung. Bestätige den Zugriff auf den gewünschten Rechner im Terminal.',
        ),
        t('Open terminal', 'Terminal öffnen'),
      ))
    )
      return
    flow.starting = true
    flow.error = ''
    render()
    try {
      flow.id = await invoke('begin_discovery', { agent, description: flow.description })
    } catch (error) {
      flow.error = discoveryError(String(error))
    } finally {
      flow.starting = false
      if (snapshot().view === 'assisted') render()
    }
  }
  async function accept() {
    if (!flow.id || !flow.result || flow.accepting || snapshot().working) return
    const { library, additions } = mergeConnections(snapshot().lib, flow.result)
    if (!additions.length) return
    flow.accepting = true
    try {
      await save(library)
      await finish()
      await installProfiles(additions.length)
    } finally {
      flow.accepting = false
    }
  }
  function watch() {
    // Background checks use only the installed client's native adapters.
    setTimeout(() => update('background'), 30000)
    setInterval(() => update('background'), 6 * 60 * 60 * 1000)
    if (snapshot().env.os === 'windows') {
      // Only local status here. The native worker owns automatic checks,
      // even with the WebView suspended or Eclipse updates set to manual.
      void companion('status')
      setInterval(() => {
        if (snapshot().view === 'updates') void companion('status')
      }, 10000)
    }
    setInterval(() => {
      const state = snapshot()
      const delay = state.info.visible === false ? 30000 : decisions.starting ? 2500 : 6000
      const elapsed = Date.now() - lastDecision
      if (!state.dragging && (elapsed >= delay || elapsed < 0)) checkDecision().catch(() => {})
    }, 1000)
    setInterval(() => {
      if (flow.id && !flow.result && snapshot().view === 'assisted') readReply()
    }, 1800)
  }
  return {
    flow,
    checkDecision,
    changeDecision,
    watch,
    update,
    companion,
    selectUpdater,
    get companionState() {
      return { skyuse, channel }
    },
    get updates() {
      return updates
    },
    get decisions() {
      return { ...decisions, busy: changingDecision }
    },
    readReply,
    launch,
    accept,
    finish,
  }
}
