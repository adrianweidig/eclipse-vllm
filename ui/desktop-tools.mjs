// Optional desktop integrations. Never replace a live editing form on a timer.
import { mergeConnections } from './connections.mjs'
import { currentLinks } from './skyuse.mjs'
import { barSky } from './model-cards.mjs'

export function createDesktopTools({
  invoke,
  t,
  snapshot,
  render,
  choose,
  place,
  save,
  installProfiles,
  explain,
  refreshView,
}) {
  const flow = { description: '', id: null, result: null, error: '', starting: false }
  let sky = null,
    skyLibrary,
    lastSky = 0,
    readingSky = false,
    readingReply = false
  let updates = { mode: 'manual', supported: false }
  const currentSky = () => currentLinks(sky, skyLibrary, snapshot().lib)
  async function checkSky() {
    if (readingSky || snapshot().env.os !== 'windows') return
    readingSky = true
    lastSky = Date.now()
    const before = currentSky()
    const library = snapshot().lib
    let next
    try {
      next = (await invoke('skyuse_status')) || null
    } catch {
      next = before ? { source: 'unknown' } : null
    } finally {
      readingSky = false
    }
    const { view, lib, dragging } = snapshot()
    if (dragging) return
    sky = next
    skyLibrary = library
    if (JSON.stringify(before) === JSON.stringify(currentSky())) return
    if (view === 'bar' && !!barSky(lib, before) !== !!barSky(lib, currentSky())) await place(false, true)
    if (['skyuse', 'bar', 'overview', 'catalog', 'appearance'].includes(view)) refreshView()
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
      document.documentElement.classList.toggle('hasUpdate', Boolean(updates.available || updates.staged))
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
      setInterval(() => {
        const state = snapshot()
        // The first IPC result can arrive after this timer is installed.
        // Re-evaluate the interval when visibility or model availability changes.
        const delay = !sky
          ? 120000
          : state.info.visible === false
            ? 30000
            : ['skyuse', 'overview', 'bar', 'catalog'].includes(state.view)
              ? 5000
              : 15000
        const elapsed = Date.now() - lastSky
        if (!state.dragging && (elapsed >= delay || elapsed < 0)) checkSky().catch(() => {})
      }, 1000)
    }
    setInterval(() => {
      if (flow.id && !flow.result && snapshot().view === 'assisted') readReply()
    }, 1800)
  }
  return {
    flow,
    checkSky,
    watch,
    update,
    get updates() {
      return updates
    },
    get sky() {
      return currentSky()
    },
    readReply,
    launch,
    accept,
    finish,
  }
}
