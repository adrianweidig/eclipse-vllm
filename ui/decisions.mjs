import { escape as e } from './state.mjs'
import { icon } from './icons.mjs'
import { D, isSpark } from './spark.mjs'

export const C = 'clef-flash'
export const sectionName = (t) => t('Decision models', 'Entscheidungsmodelle')
const protocolName = (v) => (v === 'systemone' ? 'System One' : 'Decide')
const compact = (t) => t('Decisions', 'Entscheidungen')
const literal = (value) =>
  /^[a-zA-Z0-9][a-zA-Z0-9_.-]*(\/[a-zA-Z0-9][a-zA-Z0-9_.-]*)?$/.test(value) && !value.includes('..')
export function originFor(p, model) {
  if (['wsl', 'linux'].includes(p.kind) && model === p.model && p.port >= 1024 && p.port <= 65535)
    return 'http://127.0.0.1:' + p.port
  const match = p.kind === 'endpoint' && /^http:\/\/127\.0\.0\.1:([1-9]\d{0,4})(?:\/v1)?\/?$/.exec(p.url)
  return match && +match[1] >= 1024 && +match[1] <= 65535 ? 'http://127.0.0.1:' + match[1] : ''
}
export function localTarget(lib, p, card) {
  if (!card?.decision || !['decision', 'vision'].includes(card.role) || !card.model || !literal(card.model))
    return ''
  const url = originFor(p, card.model)
  return lib.profiles.some(isSpark) && ['http://127.0.0.1:8002', 'http://127.0.0.1:8101'].includes(url)
    ? ''
    : url
}

// A separately saved connection to the exact same N1X model stays
// editable in Services. Suppress its duplicate slot and catalogue row.
export function represented(lib, p, card) {
  if (localTarget(lib, p, card)) return true
  if (!lib.profiles.some(isSpark) || !card?.model || !['auto', 'decision', 'vision'].includes(card.role))
    return false
  const base = originFor(p, card.model)
  return (
    (base === 'http://127.0.0.1:8002' && card.model === D) ||
    (base === 'http://127.0.0.1:8101' && card.model === 'Cloudflare/clef-flash')
  )
}

export function hasLease(status) {
  const now = Date.now() / 1000
  return (
    !!status?.active &&
    status.active === status.selected &&
    Number.isSafeInteger(status.expiresAt) &&
    status.expiresAt > now &&
    status.expiresAt <= now + 60 &&
    !status.starting &&
    !status.reconnecting
  )
}
export function localClef(status) {
  const selected = status?.selected === C
  const owned = !!status?.clefOwned || (selected && !!status.started)
  const ready =
    !(selected && status.reconnecting) && (status?.clef === 'ready' || (selected && hasLease(status)))
  const loading = selected && !!status.starting
  return { owned, ready, loading, canStop: owned && (ready || loading || !!status?.clefOwned) }
}

function nvidiaPhase(gpu) {
  if (!gpu?.state || gpu.error || ['offline', 'checking', 'unavailable'].includes(gpu.state)) return 'unknown'
  const solo = gpu.variant === D || gpu.model === D
  const requested = solo || gpu.settings?.with_decision
  if (gpu.profile === 'gaming') return 'off'
  if (
    gpu.decision_ready &&
    gpu.state === 'ready' &&
    gpu.desired === 'on' &&
    gpu.ready &&
    (solo || (requested && gpu.chat_ready))
  )
    return 'ready'
  if (gpu.state === 'ready' && (requested || gpu.decision_ready)) return 'unknown'
  if (requested && gpu.state === 'starting') return 'starting'
  if (requested && gpu.state === 'failed' && !gpu.clean_exit) return 'failed'
  if (gpu.prepared?.[D] === false) return 'missing'
  return 'off'
}

export function records({ lib, t, report, r, serviceReports, decisions }) {
  const spark = lib.profiles.find(isSpark)
  const status = decisions || {}
  const valid = hasLease(status)
  const dataFor = (p) => (p.id === lib.active ? report || r : serviceReports?.get(p.id))
  const list = []
  if (spark) {
    const gpu = dataFor(spark)
    list.push(
      {
        id: D,
        name: 'NVIDIA Nemotron Decision',
        short: 'NVIDIA Decision',
        model: D,
        protocol: 'decide',
        image: false,
        motion: true,
        origin: 'http://127.0.0.1:8002',
        auth: spark.sparkMode === 'supervisor' ? 'asus-engine' : 'env',
        profile: spark,
        control: true,
        info: t('Text ranking · NVFP4 · 8K', 'Textauswahl · NVFP4 · 8K'),
        phase: nvidiaPhase(gpu),
        paired: gpu?.desired === 'on' && gpu.variant !== D && gpu.settings?.with_decision === true,
        busy: !!(
          gpu?.active ||
          gpu?.queued ||
          gpu?.decision_metrics?.running ||
          gpu?.decision_metrics?.waiting
        ),
        gaming: gpu?.profile === 'gaming',
      },
      {
        id: C,
        name: 'Clef Flash',
        short: 'Clef Flash',
        model: 'Cloudflare/clef-flash',
        protocol: 'systemone',
        image: true,
        motion: true,
        origin: 'http://127.0.0.1:8101',
        auth: 'none',
        profile: spark,
        control: !localClef(status).ready || localClef(status).owned,
        info: t('Text and images · BF16 · 8K', 'Text und Bild · BF16 · 8K'),
        phase: status.clef || 'unknown',
        gaming: gpu?.profile === 'gaming',
      },
    )
  }
  for (const p of lib.profiles) {
    const card = lib.cards?.find((c) => c.profile === p.id)
    const origin = localTarget(lib, p, card)
    if (!origin) continue
    const { protocol, image, motion, authenticated } = card.decision
    const api = dataFor(p)
    const name = card.alias || card.model.split('/').pop()
    list.push({
      id: p.id,
      name,
      short: name,
      model: card.model,
      protocol,
      image,
      motion,
      origin,
      profile: p,
      auth: authenticated ? 'env' : 'none',
      control: p.kind !== 'endpoint' || !!p.controller,
      info: p.name,
      phase:
        api?.state === 'ready' && !api.error
          ? api.models?.includes(card.model)
            ? 'ready'
            : 'other'
          : api?.state === 'auth'
            ? 'auth'
            : api?.state === 'offline'
              ? 'off'
              : 'unknown',
    })
  }
  return list.map((m) => {
    const selected = m.id === status.selected
    const active = selected && valid
    const phase = active
      ? 'ready'
      : selected && status.reconnecting
        ? 'reconnecting'
        : selected && status.starting
          ? 'starting'
          : m.phase
    const ready = phase === 'ready'
    const state = active
      ? t('Active · Ready', 'Aktiv · Bereit')
      : {
          ready: t('Ready', 'Bereit'),
          off: t('Off', 'Aus'),
          missing: t('Not installed', 'Fehlt lokal'),
          starting: t('Loading', 'Lädt'),
          reconnecting: t('Reconnecting', 'Warte auf Dienst'),
          auth: t('Key required', 'Schlüssel fehlt'),
          other: t('Other ID', 'Andere ID'),
          failed: t('Failed', 'Fehler'),
        }[phase] || t('Unchecked', 'Ungeprüft')
    const inputs = [
      t('Text', 'Text'),
      m.image ? t('Image', 'Bild') : '',
      m.motion ? t('Motion facts', 'Bewegungsdaten') : '',
    ]
      .filter(Boolean)
      .join(' · ')
    const capable = m.image || m.motion
    const client = capable
      ? 'SkyUse · ' +
        (m.image && m.motion
          ? t('Image + motion', 'Bild + Bewegung')
          : m.image
            ? t('Image', 'Bild')
            : t('Motion', 'Bewegung'))
      : t('Text clients', 'Text-Clients')
    return { ...m, phase, active, ready, selected, state, inputs, client, capable }
  })
}

export const hasChooser = (lib) =>
  lib.profiles.some(isSpark) ||
  lib.profiles.some((p) =>
    localTarget(
      lib,
      p,
      lib.cards?.find((c) => c.profile === p.id),
    ),
  )
export const visibleChooser = (lib) => hasChooser(lib) && !lib.sparkBar.hidden.includes('decisions')
export function describeActive(ctx) {
  const { t } = ctx
  const rows = records(ctx)
  const m = rows.find((x) => x.active) || rows.find((x) => x.selected)
  const usable = rows.filter((x) => x.ready)
  const free = usable.length === 1 ? usable[0] : null
  const label = m?.short || free?.short || compact(t)
  const summary = m?.active
    ? t('Ready', 'Bereit') + ' · ' + (m.capable ? 'SkyUse + API' : 'API')
    : m?.selected && !m.ready
      ? m.state
      : usable.length
        ? t('Ready · Select', 'Bereit · Wählen')
        : rows.some((x) => x.phase === 'unknown')
          ? t('Check · Select', 'Prüfen · Wählen')
          : t('Off · Select', 'Aus · Wählen')
  const detail = m?.active
    ? [m.name, m.inputs, m.client, t('Local API clients', 'Lokale API-Clients')].join(' · ')
    : [
        sectionName(t),
        t('No shared connection', 'Keine Freigabe für Clients'),
        ...rows.map((x) => x.name + ' · ' + x.state),
      ].join(' · ')
  return { label, summary, detail, connected: !!m?.active }
}

export function decisionChip(ctx) {
  if (!visibleChooser(ctx.lib)) return ''
  const a = describeActive(ctx)
  return `<button type="button" class="linkedSlot decisionChip ${a.connected ? 'confirmed' : ''}" data-act="decisions" aria-label="${e(a.detail)}" title="${e(a.detail)}"><span><strong>${e(a.label)}</strong><small>${e(a.summary)}</small></span>${icon('next', 13)}</button>`
}

function actionFor(m, t) {
  if (m.phase === 'reconnecting') return ['decision-disconnect', t('Disconnect', 'Trennen'), 'close']
  if (m.selected && m.phase === 'starting' && m.control) return ['decision-stop', t('Stop', 'Stopp'), 'stop']
  if (m.active)
    return m.control
      ? ['decision-stop', t('Stop', 'Stopp'), 'stop']
      : ['decision-disconnect', t('Disconnect', 'Trennen'), 'close']
  if (m.ready || !m.control) return ['decision-use', t('Use', 'Nutzen'), 'check']
  if (m.phase === 'missing' && m.id === D)
    return ['decision-options', t('Prepare', 'Vorbereiten'), 'download']
  return ['decision-start', t('Start', 'Starten'), 'play']
}
const control = (key, id, title, glyph, styles = '', disabled = false) =>
  `<button type="button" data-act="${key}" data-value="${e(id)}" class="${styles}" ${disabled ? 'disabled' : ''} title="${e(title)}" aria-label="${e(title)}">${icon(glyph, 15)}${styles.includes('mini') ? '' : e(title)}</button>`

function blocked(ctx, m, action) {
  return (
    ctx.decisions?.busy ||
    ctx.pending ||
    (m.gaming && action === 'decision-start') ||
    (m.phase === 'starting' && !m.selected) ||
    (m.busy && !['decision-use', 'decision-disconnect'].includes(action))
  )
}

export function decisionRow(m, ctx) {
  const { t } = ctx
  const [action, title, glyph] = actionFor(m, t)
  const status = m.active ? m.client : protocolName(m.protocol)
  const locked = blocked(ctx, m, action)
  return `<div class="decisionRow ${m.active ? 'connected' : ''}" data-model="${e(m.id)}">
    <button class="decisionName" data-act="decision-open" data-value="${e(m.id)}" title="${e(m.name + ' · ' + m.inputs)}">
      <span class="decisionIcon">${icon(m.image ? 'vision' : 'rank', 20)}</span><span><strong>${e(m.name)}</strong><small>${e(m.info + ' · ' + status)}</small></span></button>
    <span class="decisionBadge ${m.ready ? 'verified' : ''}">${e(m.state)}</span>
    ${control(action, m.id, title, glyph, 'small decisionRun ' + (m.selected ? 'danger' : 'primary'), locked)}
    ${control('decision-open', m.id, t('Options', 'Optionen') + ' · ' + m.name, 'tune', 'mini flat')}
  </div>`
}

export function decisionGroup(ctx, limit = Infinity) {
  const rows = records(ctx),
    { t } = ctx
  if (!rows.length) return ''
  const active = rows.find((m) => m.active)
  const selected = rows.find((m) => m.selected)
  const list = rows.length > limit && selected ? [selected, ...rows.filter((m) => m !== selected)] : rows
  const title = active
    ? active.name + ' · ' + active.client
    : t('No active connection', 'Kein Modell freigegeben')
  return `<section class="decisionGroup"><div class="spHead"><h4>${sectionName(t)}</h4>
    <button class="small flat decisionLink" data-act="decisions" title="${e(title)}">${e(active ? t('Available to clients', 'Für Clients bereit') : t('Select model', 'Modell wählen'))}${icon('next', 14)}</button></div>
    <div class="decisionRows">${list
      .slice(0, limit)
      .map((m) => decisionRow(m, ctx))
      .join('')}</div></section>`
}

export function focusedChoice(rows, focus) {
  return (
    rows.find((x) => x.id === focus) || rows.find((x) => x.selected) || rows.find((x) => x.ready) || rows[0]
  )
}

export function decisionView(ctx, focus) {
  const { t, button } = ctx
  const rows = records(ctx)
  const current = rows.find((m) => m.active)
  const m = focusedChoice(rows, focus)
  const link = current
    ? current.name + ' · ' + current.client + ' · ' + t('Local API clients', 'Lokale API-Clients')
    : t('No model is shared with clients', 'Kein Modell für Clients freigegeben')
  const issue = rows.some((item) => item.phase === 'reconnecting') ? 'reconnecting' : ctx.decisions?.issue
  const warning = {
    reconnecting: t(
      'Sharing paused. Eclipse will reconnect when the same model is ready.',
      'Freigabe pausiert. Eclipse verbindet sich wieder, sobald dasselbe Modell bereit ist.',
    ),
    unavailable: t('Cannot check the shared connection.', 'Freigabe konnte nicht geprüft werden.'),
    write: t(
      'Cannot write the client file. Check permissions.',
      'Die Clientdatei kann nicht geschrieben werden. Berechtigungen prüfen.',
    ),
    other: t(
      'Model or service changed. Check the connection.',
      'Modell oder Dienst geändert. Verbindung prüfen.',
    ),
    auth: t(
      'Key required. Open the saved connection and enter it again.',
      'Schlüssel fehlt. In der gespeicherten Verbindung erneut eingeben.',
    ),
    failed: t(
      'Service check failed. Check the model and its host.',
      'Dienstprüfung fehlgeschlagen. Modell und Host prüfen.',
    ),
    off: t(
      'The service is offline. Select a model to reconnect.',
      'Der Dienst ist aus. Zum Verbinden ein Modell wählen.',
    ),
  }[issue]
  const header = `<div class="spread"><h2>${sectionName(t)}</h2>${button('decision-refresh', t('Refresh', 'Aktualisieren'), 'refresh', 'small')}</div>
    <div class="decisionSummary ${current ? 'connected' : ''}"><span></span><strong>${e(warning && !current ? warning : link)}</strong></div>`
  if (!m)
    return (
      header +
      `<p>${t('Pin an exact model ID to a local vLLM connection and select its decision protocol.', 'Hinterlege eine feste Modell-ID und das Entscheidungsprotokoll bei einer lokalen vLLM-Verbindung.')}</p>${button('catalog', t('Models', 'Modelle'), 'cube')}`
    )
  const [action, title, glyph] = actionFor(m, t)
  const locked = blocked(ctx, m, action)
  const clientSupport = m.capable
    ? m.client + ' · ' + t('Local API clients', 'Lokale API-Clients')
    : t('Local text selection clients', 'Lokale Clients für Textauswahl')
  const auth =
    m.auth === 'none'
      ? t('Local, no key', 'Lokal, ohne Schlüssel')
      : m.auth === 'asus-engine'
        ? t('ASUS engine key · fixed binding', 'ASUS-Engine-Schlüssel · feste Bindung')
        : 'ECLIPSE_DECISION_API_KEY'
  const fields = [
    [t('Input', 'Eingaben'), m.inputs],
    [t('Compatible clients', 'Kompatible Clients'), clientSupport],
    [t('Protocol', 'Protokoll'), protocolName(m.protocol) + ' · /v1/' + m.protocol],
    [t('Access', 'Zugang'), auth],
    [t('Model ID', 'Modell-ID'), m.model],
    [t('Endpoint', 'Endpunkt'), m.origin],
  ]
  const instructions =
    m.id === C && !m.control
      ? t(
          'Existing local service. Disconnecting leaves it running.',
          'Bereits laufender lokaler Dienst. Beim Trennen läuft er weiter.',
        )
      : m.id === C
        ? t(
            'Uses a local vLLM image and a cached, pinned Clef snapshot. Start checks GPU headroom first.',
            'Verwendet ein lokales vLLM-Image und den festgelegten Clef-Modellstand im Cache. Vor dem Start prüft Eclipse die GPU-Reserve.',
          )
        : m.id === D
          ? t(
              'NVIDIA can run alone or alongside a chat model. Pairing can reload the chat service.',
              'NVIDIA kann allein oder parallel zum Chat laufen. Beim Koppeln kann der Chatdienst neu laden.',
            )
          : m.control
            ? t(
                'Service control uses the host saved with this profile.',
                'Die Dienststeuerung verwendet den im Profil gespeicherten Host.',
              )
            : t(
                'An API without a linked host supports connecting and disconnecting.',
                'Bei einer API ohne verknüpften Host kannst du die Clientverbindung herstellen und trennen.',
              )
  const controls = `${m.id !== C ? control('decision-options', m.id, m.id === D ? t('Options & test', 'Optionen und Test') : t('Edit connection', 'Verbindung bearbeiten'), 'tune', 'small flat') : ''}
      ${m.active && m.control ? control('decision-disconnect', m.id, t('Disconnect clients', 'Clients trennen'), 'close', 'small flat', ctx.decisions?.busy || ctx.pending) : ''}
      ${!m.active && m.ready && m.control ? control('decision-stop', m.id, t('Stop service', 'Dienst stoppen'), 'stop', 'small danger', locked || m.busy) : ''}
      ${control(action, m.id, title, glyph, 'decisionRun ' + (m.selected ? 'danger' : 'primary'), locked)}`
  const details = t(
    'Compatible clients use the selected service via decision.json. Local client settings take precedence.',
    'Kompatible Clients lesen den aktiven Dienst aus decision.json. Manuelle Einstellungen im Client haben Vorrang.',
  )
  return `<section class="decisionsPage">${header}
    <div class="decisionChoices" role="group" aria-label="${sectionName(t)}">${rows
      .map(
        (
          item,
        ) => `<button data-act="decision-open" data-value="${e(item.id)}" aria-pressed="${item.id === m.id}" class="${item.ready ? 'verified' : ''}">
    ${icon(item.image ? 'vision' : 'rank', 18)}<span><strong>${e(item.name)}</strong><small>${e(item.state)}</small></span></button>`,
      )
      .join('')}</div>
    <div class="decisionPanel"><div class="spread"><h3>${e(m.name)}</h3><span class="decisionBadge ${m.ready ? 'verified' : ''}">${e(m.state)}</span></div>
    <dl>${fields.map(([name, value]) => `<div><dt>${e(name)}</dt><dd title="${e(value)}">${e(value)}</dd></div>`).join('')}</dl>
    <p>${e(instructions)}</p>
    ${m.auth === 'env' ? `<p>${t('Set the key in the client. For SkyUse, bind SKYUSE_TRUSTED_DECISION to', 'Schlüssel im Client einrichten. Für SkyUse zusätzlich SKYUSE_TRUSTED_DECISION setzen auf')} <code>${e([m.origin, m.model, m.protocol].join('|'))}</code></p>` : ''}
    <footer>${controls}</footer></div>
    <div class="note">${icon('info')}<span>${e(details)}</span></div>
    <footer>${button('catalog', t('All models', 'Alle Modelle'), 'back', 'flat small')}${button('add', t('Connect model', 'Modell anbinden'), 'plus', 'flat small')}${button('bar', t('Show bar', 'Leiste anzeigen'), 'bar', 'small')}</footer></section>`
}

export function decisionFields(ctx, card, p) {
  const { t, select, lib } = ctx
  const d = card.decision
  const check = (name, label, checked, disabled = false) =>
    `<label class="spCheck"><input type="checkbox" name="${name}" ${checked ? 'checked' : ''} ${disabled ? 'disabled' : ''}>${e(label)}</label>`
  const enabled = localTarget(lib, p, { ...card, role: 'decision', decision: d || {} })
  const localHost = p.kind === 'endpoint' ? !!originFor(p, card.model) : ['linux', 'wsl'].includes(p.kind)
  const reserved =
    lib.profiles.some(isSpark) &&
    ['http://127.0.0.1:8002', 'http://127.0.0.1:8101'].includes(originFor(p, p.model))
  const help = !localHost
    ? t(
        'This connection stays in Models. Client sharing requires a local HTTP endpoint on 127.0.0.1, port 1024 or higher.',
        'Diese Verbindung bleibt unter Modelle. Für lokale Clients wird ein HTTP-Endpunkt auf 127.0.0.1 ab Port 1024 benötigt.',
      )
    : reserved
      ? t(
          'Use the corresponding built-in N1X entry for this address.',
          'Für diese Adresse ist der zugehörige N1X-Eintrag bereits vorhanden.',
        )
      : t(
          'Choose a fixed model ID from this local service.',
          'Wähle die feste Modell-ID dieses lokalen Dienstes.',
        )
  return `<fieldset class="decisionFields" ${!['decision', 'vision'].includes(card.role) ? 'hidden' : ''}>
    <legend>${t('Connection for local clients', 'Verbindung für lokale Clients')}</legend>
    <p data-local-help ${enabled ? 'hidden' : ''}>${e(help)}</p>
    <div data-local-fields ${enabled ? '' : 'hidden'}>
    ${select('decisionProtocol', t('Protocol', 'Protokoll'), d?.protocol || '', [
      ['', t('Display only', 'Nur anzeigen')],
      ['decide', 'Decide · /v1/decide'],
      ['systemone', 'System One · /v1/systemone'],
    ])}
    <div class="decisionFlags" ${d ? '' : 'hidden'}>${check('decisionImage', t('Image', 'Bild'), d?.image, d?.protocol !== 'systemone')}${check('decisionMotion', t('Motion facts', 'Bewegungsdaten'), d?.motion)}${check('decisionAuth', t('Client key', 'Client-Schlüssel'), d?.authenticated)}</div>
    <p>${t('Enable only inputs accepted by this service. Text choice is required.', 'Nur unterstützte Eingaben aktivieren. Textauswahl wird vorausgesetzt.')}</p></div></fieldset>`
}

export function decisionForm(form, lib, p) {
  const f = form.elements
  const show = f.role.value === 'decision'
  const id = f.model.value === ':manual' ? f.customId.value.trim() : f.model.value
  const allowed = show && !!localTarget(lib, p, { role: 'decision', model: id, decision: {} })
  form.querySelector('.decisionFields').hidden = !show
  form.querySelector('[data-local-fields]').hidden = !allowed
  form.querySelector('[data-local-help]').hidden = !!allowed
  form.querySelector('.decisionFlags').hidden = !f.decisionProtocol.value
  f.decisionImage.disabled = f.decisionProtocol.value !== 'systemone'
  if (f.decisionImage.disabled) f.decisionImage.checked = false
  f.decisionProtocol.disabled = !allowed
  const managed = allowed && !!f.decisionProtocol.value
  f.pinned.parentElement.hidden = managed
  form.querySelector('.cardHint').hidden = managed
  form.querySelector('.decisionHint').hidden = !managed
}
export function readOptions(values) {
  const protocol = values.get('decisionProtocol')
  if (values.get('role') !== 'decision' || !['decide', 'systemone'].includes(protocol)) return {}
  return {
    decision: {
      protocol,
      image: protocol === 'systemone' && values.has('decisionImage'),
      motion: values.has('decisionMotion'),
      authenticated: values.has('decisionAuth'),
    },
  }
}
