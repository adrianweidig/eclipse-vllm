import {
  blankLibrary,
  blankProfile,
  localKind,
  upsert,
  escape as e,
  canControl,
  barWidth,
  promptTarget,
  asPercent,
  defaultImage,
  versionTag,
} from './state.mjs'
import { icon as i } from './icons.mjs'
import { isSpark, stripWidth, family, Q, D } from './spark.mjs'
import { createSpark, sparkError } from './spark-controls.mjs'
import { createDesktopTools } from './desktop-tools.mjs'
import { discoveryView } from './connections.mjs'
import {
  catalog,
  cardFor,
  describe,
  displayId,
  editCard,
  group,
  inferRole,
  menuOptions,
  pinLayout,
  pinnedOthers,
  pinSlots,
  rail,
  roleOptions,
  roles,
  setCard,
  toggleDisplay,
} from './model-cards.mjs'
import {
  C,
  records,
  decisionView,
  decisionChip,
  focusedChoice,
  visibleChooser,
  hasChooser,
  decisionForm,
  readOptions,
  represented,
} from './decisions.mjs'
import { updateView } from './updates.mjs'

const $ = (sel) => document.querySelector(sel)
const root = $('#app'),
  dialog = $('#dialog')
const { invoke } = window.__TAURI__.core
const win = window.__TAURI__.window.getCurrentWindow()
let lib = blankLibrary(navigator.language),
  env = {},
  view = 'welcome',
  draft,
  assistant = 'codex',
  report = null
let info = { list: [] },
  detected = { aliases: [], distros: [] },
  login = null,
  checking = false,
  busy = '',
  broken = false
let noticeTimer,
  request = 0,
  startKind,
  lastTopology = '',
  dragging = false
const sessionKeys = new Map()
const t = (en, de) => (lib.language === 'de' ? de : en)
const active = () => lib.profiles.find((p) => p.id === lib.active)
const current = () => draft || active()
const text = (name) =>
  ({
    services: t('Services', 'Dienste'),
    overview: t('Overview', 'Übersicht'),
    connection: t('Connection', 'Verbindung'),
    runtime: t('Model & memory', 'Modell & Speicher'),
    models: t('N1X settings', 'N1X-Einstellungen'),
    trial: t('Quick test', 'Kurztest'),
    access: t('API access', 'API-Zugang'),
    assistant: t('Setup assistant', 'Setup-Assistent'),
    catalog: t('Models', 'Modelle'),
    decisions: t('Decisions', 'Entscheidungen'),
    updates: 'Updates',
    appearance: t('Control bar', 'Modellleiste'),
  })[name]
const statusName = () =>
  report?.container === 'running' && report?.state !== 'ready'
    ? t('Service on', 'Dienst an')
    : {
        ready: t('Online', 'Bereit'),
        offline: t('Offline', 'Offline'),
        auth: t('Key required', 'Schlüssel fehlt'),
        unsupported: t('Unknown server', 'Unbekannter Server'),
      }[report?.state] ||
      (report?.container === 'running'
        ? t('Loading', 'Lädt')
        : checking
          ? t('Checking', 'Prüfe')
          : t('Idle', 'Inaktiv'))
const names = { wsl: 'WSL 2', linux: 'Linux', ssh: 'SSH', endpoint: 'API' }
const mark = '<img class="mark" src="eclipse.png" alt="">'
const button = (id, label, ico = '', style = '', extra = '') =>
  `<button type="button" class="${style}" data-act="${id}" ${extra}>${ico ? i(ico) : ''}${e(label)}</button>`
const mini = (id, title, ico, style = '') =>
  button(id, '', ico, 'mini ' + style, `aria-label="${e(title)}" title="${e(title)}"`)
const option = (key, label, selected) =>
  `<option value="${e(key)}" ${selected === key ? 'selected' : ''}>${e(label)}</option>`
function say(msg, error = false) {
  const box = $('#notice')
  box.className = error ? 'error' : ''
  box.textContent = msg
  box.hidden = false
  clearTimeout(noticeTimer)
  noticeTimer = setTimeout(
    () => {
      box.hidden = true
    },
    error ? 9000 : 3500,
  )
}
function explain(code) {
  const messages = {
    decision_target: t(
      'Select a fixed local model and protocol first.',
      'Zuerst ein festes lokales Modell und Protokoll wählen.',
    ),
    decision_changed: t(
      'Selection changed. Check the current model.',
      'Die Auswahl hat sich geändert. Aktives Modell prüfen.',
    ),
    decision_busy: t('A model operation is still in progress.', 'Ein Modellvorgang läuft noch.'),
    decision_write: t(
      'The local client connection could not be saved.',
      'Die lokale Clientverbindung konnte nicht gespeichert werden.',
    ),
    decision_pair: t(
      'Wait for chat requests to finish and confirm the pairing change.',
      'Laufende Chatanfragen abwarten und Änderung der Kopplung bestätigen.',
    ),
    decision_conflict: t(
      'Turn off NVIDIA pairing in the chat settings or switch the selected decision model first.',
      'NVIDIA-Kopplung im Chatprofil deaktivieren oder zunächst das Entscheidungsmodell wechseln.',
    ),
    decision_budget: t(
      'GPU temperature or available memory prevents loading.',
      'GPU zu warm oder zu wenig freier Speicher.',
    ),
    decision_cache: t(
      'The pinned vLLM image or local Clef weights are missing. Connect an existing System One API or check your cache.',
      'Das passende vLLM-Image oder die Clef-Gewichte fehlen. Bestehende System-One-API anbinden oder Cache prüfen.',
    ),
    decision_other: t(
      'A different service answered. Check the model ID and protocol.',
      'Ein anderer Dienst hat geantwortet. Modell-ID und Protokoll prüfen.',
    ),
    service: t(
      'Choose a supported vLLM container or systemd unit on this host.',
      'Unterstützten vLLM-Container oder systemd-Dienst auf diesem Host wählen.',
    ),
    permission: t(
      'Your host account cannot control this service. Check local permissions.',
      'Das Hostkonto darf diesen Dienst nicht steuern. Lokale Berechtigungen prüfen.',
    ),
    busy: t('Service state changed. Check again.', 'Dienstzustand geändert. Erneut prüfen.'),
    network: t(
      'No connection. Check the URL, certificate and server.',
      'Keine Verbindung. URL, Zertifikat und Server prüfen.',
    ),
    unsupported: t(
      'Expected vLLM with /version, /v1/models and a vLLM signature.',
      'vLLM mit /version, /v1/models und vLLM-Kennung erwartet.',
    ),
    auth: t(
      'A session key is required. Add it under Connection.',
      'Sitzungsschlüssel unter Verbindung ergänzen.',
    ),
    read_only: t(
      'Link a Docker container or systemd unit to enable start, stop and restart.',
      'Verbinde einen Docker-Container oder systemd-Dienst für Start, Stopp und Neustart.',
    ),
    docker: t(
      'Docker is unavailable. Check GPU support and Docker access with the setup assistant.',
      'Docker ist nicht erreichbar. GPU und Docker-Zugriff mit dem Assistenten prüfen.',
    ),
    not_owned: t(
      'Check the container owner or link an existing service.',
      'Container-Zuordnung prüfen oder vorhandenen Dienst verbinden.',
    ),
    running: t(
      'Already running. Stop before changing models.',
      'Bereits aktiv. Vor dem Modellwechsel stoppen.',
    ),
    start: t(
      'Start failed. Check Docker, the port, model access, image and available GPU memory.',
      'Start fehlgeschlagen. Docker, Port, Modellzugriff, Image und GPU-Speicher prüfen.',
    ),
    stop: t(
      'Stop failed. Verify the container on the host.',
      'Stopp fehlgeschlagen. Container auf dem Ziel prüfen.',
    ),
    ssh: t(
      'Check the host alias, known host key, SSH agent and Python 3 on the server.',
      'Host-Alias, bekannten Hostschlüssel, SSH-Agent und Python 3 auf dem Server prüfen.',
    ),
    wsl: t(
      'Check the selected WSL 2 distribution and /usr/bin/python3.',
      'WSL-2-Distribution und /usr/bin/python3 prüfen.',
    ),
    model: t('Enter a Hugging Face model ID first.', 'Zuerst eine Hugging-Face-Modell-ID eingeben.'),
    timeout: t(
      'Timed out. Check the host before retrying.',
      'Zeitlimit erreicht. Ziel vor dem nächsten Versuch prüfen.',
    ),
    protocol: t('Unexpected server response.', 'Unerwartete Antwort des Servers.'),
    cli_missing: t(
      'Install the official CLI, then check again.',
      'Offizielle CLI installieren und erneut prüfen.',
    ),
    terminal: t(
      'No supported terminal found. Copy the brief instead.',
      'Kein unterstütztes Terminal gefunden. Auftrag kopieren.',
    ),
    invalid: t('Please check your settings.', 'Einstellungen prüfen.'),
    cache: t(
      'The Hugging Face hub path must be a regular local directory.',
      'Der Hugging-Face-Cache muss ein regulärer lokaler Ordner sein.',
    ),
    missing: t(
      'Required program missing. Check the installation.',
      'Ein benötigtes Programm fehlt. Installation prüfen.',
    ),
  }
  if (isSpark(current())) {
    if (code === 'auth')
      return t(
        'Could not verify the local service or user. Check the original installation.',
        'Lokaler Dienst oder Benutzer konnte nicht bestätigt werden. Installation prüfen.',
      )
    if (code === 'network')
      return t(
        'Local supervisor unavailable. Check its status.',
        'Lokaler Supervisor nicht erreichbar. Status prüfen.',
      )
  }
  return sparkError(code, t) || (Object.hasOwn(messages, code) ? messages[code] : String(code).slice(0, 200))
}
function choose(title, body, ok, danger = false) {
  dialog.innerHTML = `<h2>${e(title)}</h2><p>${e(body)}</p><form method="dialog" class="actions">
    <button value="cancel" autofocus>${t('Cancel', 'Abbrechen')}</button><button class="${danger ? 'danger' : 'primary'}" value="yes">${e(ok)}</button></form>`
  dialog.returnValue = 'cancel'
  dialog.showModal()
  return new Promise((resolve) => (dialog.onclose = () => resolve(dialog.returnValue === 'yes')))
}
function heading() {
  return `<header data-tauri-drag-region><div class="brand" data-tauri-drag-region>${mark}<strong>Eclipse</strong><span>vLLM</span></div>
    <div class="grow" data-tauri-drag-region></div>
    ${button('language', lib.language === 'de' ? 'EN' : 'DE', 'globe', 'flat language')}
    ${view === 'welcome' ? mini('updates', t('Eclipse updates', 'Eclipse-Updates'), 'download', 'flat updateLink') : ''}
    ${active() && view !== 'assisted' ? button('bar', t('Compact bar', 'Kompakte Leiste'), 'bar', 'flat') : ''}
    <span class="divider"></span>${mini('minimize', t('Minimize', 'Minimieren'), 'minus')}${mini('hide', t('Keep Eclipse running in the system tray', 'Im Infobereich weiterlaufen lassen'), 'close', 'close')}</header>`
}
function welcome() {
  const local = localKind(env.os)
  const choices = [
    [
      local || 'unsupported',
      'desktop',
      local === 'wsl'
        ? 'Windows + WSL 2'
        : local === 'linux'
          ? 'Linux + Docker'
          : t('Local on Mac', 'Lokal am Mac'),
      local
        ? t('Manage a local NVIDIA GPU host with Docker.', 'Lokalen NVIDIA-Rechner mit Docker steuern.')
        : t(
            'Use SSH or an existing vLLM endpoint on this Mac.',
            'Am Mac per SSH oder über eine vLLM-API verbinden.',
          ),
    ],
    [
      'ssh',
      'server',
      t('Remote via SSH', 'Server über SSH'),
      t('Manage DGX Spark or a Linux GPU server.', 'DGX Spark oder Linux-GPU-Server verwalten.'),
    ],
    [
      'endpoint',
      'globe',
      t('Existing vLLM API', 'Vorhandene vLLM-API'),
      t('Link an API to a Docker or systemd service.', 'API mit Docker oder systemd verbinden.'),
    ],
  ]
  const showSpark = env.os === 'windows' && !lib.profiles.some(isSpark)
  return `<section class="welcome ${showSpark ? 'withSpark' : ''}">
    <div class="hero"><span class="eyebrow">${t('GET STARTED', 'EINRICHTUNG')} &nbsp; / &nbsp; ECLIPSE ${e(env.version)}</span>
      <h1>${t('Where does your<br>vLLM server run?', 'Wo läuft dein<br>vLLM-Server?')}</h1>
      <p>${t('Choose a connection for your first profile.<br>You can change it or add more later.', 'Wähle die Verbindung für dein erstes Profil.<br>Weitere Ziele kannst du später hinzufügen.')}</p>
    </div>
    <div class="choices">${choices
      .map(
        ([
          kind,
          ico,
          title,
          desc,
        ]) => `<button class="choice ${kind === startKind ? 'selected' : ''}" data-act="pick" data-value="${kind}" ${kind === 'unsupported' ? 'disabled' : ''}>
      <div class="spread"><span class="badgeIcon">${i(ico, 23)}</span><span class="radio">${kind === startKind ? i('check', 14) : ''}</span></div>
      <strong>${title}</strong><span>${desc}</span></button>`,
      )
      .join('')}</div>
    ${
      showSpark
        ? `<button type="button" class="spWelcome ${startKind === 'spark' ? 'selected' : ''}" data-act="pick" data-value="spark" aria-pressed="${startKind === 'spark'}">
       <span class="spChip">${i('chip', 22)}</span><strong>RTX Spark N1X</strong><span>${t('Qwen 4, Mistral 5 Nano and Decision', 'Qwen 4, Mistral 5 Nano und Decision')}</span>
       <small>${env.sparkInstalled ? t('Local setup found', 'Installation erkannt') : spark.device.n1x ? t('N1X detected', 'N1X erkannt') : 'ASUS ProArt'}</small>${i(startKind === 'spark' ? 'check' : 'next')}</button>`
        : ''
    }
    <footer>${button('assisted', t('Find connections with AI', 'Mit KI verbinden'), 'spark', 'assistCTA')}
    <div class="actions">${active() ? button('overview', t('Cancel', 'Abbrechen'), '', 'flat') : ''}${button('continue', t('Continue', 'Weiter'), 'right', 'primary reverse')}</div></footer>
  </section>`
}
function dot(tracked) {
  const label = report?.state === 'ready' || tracked.card.model ? tracked.status : statusName()
  return `<span class="pill ${tracked.confirmed ? 'good' : ''}"><b></b>${e(label)}</span>`
}
function sidebar() {
  const p = current()
  const fresh = !lib.profiles.some((x) => x.id === p?.id)
  const nav = [
    ['overview', 'dash'],
    ['catalog', 'cube'],
    ...(hasChooser(lib) ? [['decisions', 'rank']] : []),
    ['services', 'power'],
    ['connection', 'server'],
    ...(isSpark(p)
      ? [
          ['models', 'chip'],
          ['trial', 'terminal'],
          ['access', 'key'],
        ]
      : [['runtime', 'cube']]),
    ['assistant', 'spark'],
    ['appearance', 'tune'],
  ]
  return `<aside>
    <span class="caption">${t('PROFILE', 'PROFIL')}</span>
    <div class="picker"><select id="active" aria-label="Profile" ${fresh ? 'disabled' : ''}>${fresh ? option('', t('New profile', 'Neues Profil'), '') : lib.profiles.map((x) => option(x.id, x.name, p.id)).join('')}</select>
    ${mini('add', t('Add profile', 'Profil hinzufügen'), 'plus')}</div>
    <nav>${nav
      .filter(([name]) => !(p.kind === 'endpoint' && name === 'runtime'))
      .map(([name, ico]) =>
        button(
          name,
          text(name),
          ico,
          view === name || (name === 'catalog' && view === 'edit-card') ? 'active' : 'flat',
          fresh &&
            [
              'overview',
              'appearance',
              'services',
              'models',
              'trial',
              'access',
              'catalog',
              'decisions',
            ].includes(name)
            ? 'disabled'
            : '',
        ),
      )
      .join('')}</nav>
    <div class="grow"></div>
    <div class="sidefoot">${button('updates', 'Updates', 'download', 'updateLink ' + (view === 'updates' ? 'active' : 'flat'), fresh ? 'disabled' : '')}
    <span>Eclipse v${e(env.version)} · ${e(env.arch)} · MIT</span></div>
  </aside>`
}
function metric(name, val, kind) {
  return `<div class="metric ${kind}"><span>${e(name)}</span><strong>${e(val ?? '—')}</strong></div>`
}
function control(p) {
  const action = canControl(p, report)
  if (busy) return button('', t('Working…', 'In Arbeit…'), 'refresh', '', 'disabled')
  if (action)
    return button(
      action,
      action === 'start'
        ? p.controller
          ? t('Start service', 'Dienst starten')
          : t('Start model', 'Modell starten')
        : t('Stop', 'Stoppen'),
      action === 'start' ? 'play' : 'stop',
      action === 'start' ? 'primary' : 'danger',
    )
  if (p.kind === 'endpoint')
    return button(
      'connection',
      p.controller ? t('Check service', 'Dienst prüfen') : t('Link service', 'Dienst verbinden'),
      'power',
      'small',
    )
  if (report?.state === 'ready' && report.container === 'absent')
    return button('attach', t('Link service', 'Dienst verbinden'), 'power', 'small')
  return button('runtime', t('Model settings', 'Modelloptionen'), 'cube', '')
}
function serviceStatus(p, r, busy, own, ready) {
  if (busy) {
    if (busy === 'start' && !p.controller)
      return t(
        'Waiting for Docker. The first download can take several minutes.',
        'Warte auf Docker. Der erste Download kann einige Minuten dauern.',
      )
    return t('Waiting for service control…', 'Warte auf die Dienststeuerung…')
  }
  if (r.serviceError) return explain(r.serviceError)
  if (r.error) return explain(r.error)
  const apiError =
    r.apiError && r.apiError !== 'network'
      ? r.apiError
      : ['auth', 'unsupported'].includes(r.state)
        ? r.state
        : ''
  if (p.controller) {
    const state =
      {
        running: t('running', 'läuft'),
        restarting: t('restarting', 'startet neu'),
        transition: t('changing state', 'wechselt den Zustand'),
        exited: t('stopped', 'gestoppt'),
        created: t('created', 'angelegt'),
      }[r.container] ||
      r.container ||
      '—'
    const note = apiError
      ? explain(apiError)
      : own && !ready
        ? t('Waiting for the API.', 'Warte auf die API.')
        : ''
    return [p.service, state, note].filter(Boolean).join(' · ')
  }
  if (apiError) return explain(apiError)
  if (r.container === 'foreign') return explain('not_owned')
  if (r.container === 'exited')
    return t(
      'Container stopped. If unexpected, check the Docker logs.',
      'Container gestoppt. Bei unerwartetem Stopp das Docker-Protokoll prüfen.',
    )
  if (own && !ready) return t('Container is running. Waiting for vLLM.', 'Container läuft. Warte auf vLLM.')
  if (r.docker === false && !ready) return explain('docker')
  if ((ready && !own) || p.kind === 'endpoint') return explain('read_only')
  if (!ready && !p.model)
    return t(
      'Select a cached model or enter a model ID.',
      'Modell aus dem Cache wählen oder Modell-ID eintragen.',
    )
  return ''
}
function overview() {
  const p = active(),
    r = report || {},
    ready = r.state === 'ready',
    own = ['running', 'paused', 'restarting'].includes(r.container)
  const tracked = describe(lib, p, r, t, tools.decisions)
  const detail = tracked.id || t('No model detected', 'Kein Modell erkannt')
  const status = serviceStatus(p, r, busy, own, ready)
  const discovered = [
    ...new Set([...(r.models || []), ...(r.cached || [])].filter((x) => typeof x === 'string')),
  ]
  return `<div class="spread"><div><div class="caption">${e(names[p.kind])} &nbsp; / &nbsp; ${e(promptTarget(p))}</div><h2>${e(p.name)}</h2></div>
      <div class="actions">${mini('discover', t('Refresh inventory', 'Modelle neu erkennen'), 'refresh', checking ? 'spin' : '')}${own && !busy ? mini('restart', t('Restart', 'Neustart'), 'power') : ''}${control(p)}</div></div>
    <div class="statusHero">
      <div><div class="modelStatus">${dot(tracked)}${button('edit-card', roles(t)[tracked.role], 'tune', 'small flat', 'data-value="' + e(p.id) + '"')}</div><h3 title="${e(detail)}">${e(detail)}</h3>
      <div class="detail">${e([tracked.usage, r.version ? 'vLLM ' + r.version : names[p.kind], r.arch, p.kind !== 'endpoint' ? 'Port ' + p.port : null].filter(Boolean).join('   ·   '))}</div></div>
    </div>
    <div class="metrics">${metric(t('Running', 'Aktiv'), r.active, 'blue')}${metric(t('Queued', 'Wartend'), r.waiting, 'gold')}${metric('KV cache', asPercent(r.cache * 100), 'blue')}${metric('GPU', asPercent(r.gpu), 'gold')}</div>
    ${status ? `<div class="note">${i('info')}<span>${e(status)}</span></div>` : ''}
    <div class="spread sectiontitle"><h4>${t('Models', 'Modelle')} <span>${discovered.length}</span></h4>
    ${p.kind === 'ssh' ? button('tunnel', t('Copy SSH tunnel', 'SSH-Tunnel kopieren'), 'copy', 'flat small') : ''}</div>
    <div class="inventory">${
      discovered
        .map(
          (id, n) =>
            `<button data-act="selectModel" data-value="${n}" class="model" ${p.kind === 'endpoint' && !displayId(id) ? 'disabled' : ''}>${i('cube')}<strong>${e(id)}</strong><small>${r.models?.includes(id) ? t('Serving', 'Geladen') : 'Cache'}</small>${i(p.kind === 'endpoint' ? 'tune' : 'next')}</button>`,
        )
        .join('') ||
      `<div class="empty">${checking ? t('Discovering…', 'Suche läuft…') : t('No models reported. Refresh after the server is ready.', 'Keine Modelle gemeldet. Nach dem Start erneut prüfen.')}</div>`
    }</div>`
}
function field(key, label, val, props = '', hint = '') {
  return `<label><span>${e(label)}</span><input name="${key}" value="${e(val)}" ${props}>${hint ? `<small>${e(hint)}</small>` : ''}</label>`
}
const select = (key, label, value, options) =>
  `<label><span>${e(label)}</span><select name="${key}">${options.map(([k, t]) => option(k, t, value)).join('')}</select></label>`
const subtitle = (title, desc) => `<h2>${e(title)}</h2><p class="subtitle">${e(desc)}</p>`
const notice = (message, ico = 'info') => `<div class="note">${i(ico)}<span>${e(message)}</span></div>`
const datalist = (key, values) =>
  `<datalist id="${key}">${values.map((a) => `<option value="${e(a)}"></option>`).join('')}</datalist>`
function formFooter(p) {
  const fresh = !lib.profiles.some((x) => x.id === p.id)
  return `<footer>
  ${fresh ? button('back', t('Back', 'Zurück'), 'back', 'flat') : button('delete', t('Remove profile', 'Profil entfernen'), '', 'flat delete')}
  <div class="actions">${fresh && (p.kind !== 'endpoint' || p.controller) && view === 'connection' ? button('assistant', t('Use assistant', 'Mit Assistent'), 'spark') : ''}
  ${button('save', t('Save & check', 'Speichern & prüfen'), 'check', 'primary')}</div></footer>`
}
let foundServices = [],
  apiOnlyChosen = false,
  serviceReports = new Map(),
  readingFleet = false
function linkService(p) {
  const local = localKind(env.os)
  const controls = [
    ...(local ? [[local, names[local]]] : []),
    ['ssh', 'SSH'],
    ['api', t('API only', 'Nur API')],
  ]
  const selected = p.controller || (apiOnlyChosen ? 'api' : '')
  const types = [
    ['docker', 'Docker'],
    ['system', 'systemd · system'],
    ['user', 'systemd · user'],
  ]
  const control = `<fieldset class="controllers"><legend>${t('Service control', 'Dienststeuerung')}</legend>
    <div class="tabs">${controls
      .map(
        ([value, name]) =>
          `<label><input required type="radio" name="controller" value="${e(value)}" ${selected === value ? 'checked' : ''}><span>${e(name)}</span></label>`,
      )
      .join('')}</div></fieldset>`
  const scope = select('serviceType', t('Manager', 'Diensttyp'), p.serviceType, types)
  const target =
    p.controller === 'linux'
      ? ''
      : field(
          'target',
          p.controller === 'ssh' ? 'SSH host / alias' : 'WSL',
          p.target,
          `list="targets" autocomplete="off" ${p.controller === 'ssh' ? 'required placeholder="spark"' : 'placeholder="Default"'}`,
        )
  return `<div class="pair">${control}${p.controller ? scope : ''}</div>${
    p.controller
      ? `<div class="pair">${target}${field(
          'service',
          t('Existing service', 'Vorhandener Dienst'),
          p.service,
          `list="services" autocomplete="off" placeholder="${p.serviceType === 'docker' ? 'vllm-server' : 'vllm.service'}"`,
        )}</div>
    ${datalist('targets', p.controller === 'ssh' ? detected.aliases : detected.distros)}
    ${datalist(
      'services',
      foundServices.map((s) => s.name),
    )}
    <div class="actions">${p.controller !== 'linux' ? button('detect', t('Find hosts', 'Ziele suchen'), 'desktop', 'small') : ''}
    ${button('findServices', t('Find vLLM services', 'vLLM-Dienste suchen'), 'refresh', 'small')}</div>
    ${foundServices.length ? `<div class="inventory">${foundServices.map((s, n) => `<button class="model" type="button" data-act="pickService" data-value="${n}">${i('server')}<strong>${e(s.name)}</strong><small>${e(s.phase)}</small>${i('check')}</button>`).join('')}</div>` : ''}
    ${notice(t('Start, stop or restart this exact service. Check that the selected host and service match the API. No sudo or container replacement.', 'Start, Stopp und Neustart gelten für genau diesen Dienst. Prüfe, dass Host und Dienst zur API gehören. Kein sudo oder Containerersatz.'))}`
      : notice(
          t(
            'Add a host connection to start, stop and restart a service even when its API is offline.',
            'Wähle einen Hostzugang, um einen Dienst auch bei ausgeschalteter API zu starten, zu stoppen und neu zu starten.',
          ),
          'power',
        )
  }`
}
function servicesPanel() {
  return `<div class="spread"><h2>${text('services')}</h2>${button('scanFleet', t('Check all', 'Alle prüfen'), 'refresh', 'small', readingFleet ? 'disabled' : '')}</div>
    <p class="subtitle">${t('One service per profile. Checking contacts each configured host.', 'Ein Dienst pro Profil. Die Prüfung kontaktiert alle hinterlegten Ziele.')}</p>
    <div class="inventory">${lib.profiles
      .map((p, n) => {
        const state = p.id === lib.active ? report : serviceReports.get(p.id)
        const action = canControl(p, state)
        const label = state?.container || state?.state || '—'
        const host =
          p.kind === 'endpoint' && p.controller
            ? `${p.target || p.controller} / ${p.service}`
            : promptTarget(p)
        const btn = (act, title, ico) =>
          button(
            'fleetAction',
            '',
            ico,
            'mini ' + (act === 'stop' ? 'danger' : ''),
            `title="${title}" aria-label="${title}" data-index="${n}" data-value="${act}"`,
          )
        return `<div class="serviceRow"><button class="flat" data-act="pickProfile" data-value="${n}">${i('server')}<span><strong>${e(p.name)}</strong><small>${e(host)}</small></span></button>
        <span>${e(label)}</span>${action === 'stop' ? btn('restart', t('Restart', 'Neustart'), 'refresh') : ''}${action ? btn(action, action === 'start' ? 'Start' : t('Stop', 'Stopp'), action === 'start' ? 'play' : 'stop') : btn('overview', t('Open', 'Öffnen'), 'next')}</div>`
      })
      .join(
        '',
      )}</div><footer>${button('add', t('Add service', 'Dienst hinzufügen'), 'plus', 'primary')}</footer>`
}
const observed = new Map()
const remember = (p, data) => {
  observed.set(p.id, Date.now())
  serviceReports.set(p.id, data)
}
async function probeSaved(p) {
  const secret = sessionKeys.get(p.id)
  const token = p.kind === 'endpoint' && secret && secret.url === p.url ? secret.token : ''
  try {
    return isSpark(p)
      ? await spark.call(p, 'probe')
      : await invoke('operate', { profile: p, action: 'probe', token })
  } catch (error) {
    return { state: 'offline', error: String(error) }
  }
}
let probingPins = false
async function checkPins() {
  let expired = false
  for (const [id, at] of observed) {
    if (Date.now() - at < 45000 && at <= Date.now()) continue
    observed.delete(id)
    if (serviceReports.delete(id)) expired = true
  }
  if (
    expired &&
    ['catalog', 'bar', 'services', 'decisions'].includes(view) &&
    !dragging &&
    !dialog.open &&
    !readingFleet
  )
    render()
  const allowed = () =>
    view === 'bar' && info.visible !== false && !dragging && !readingFleet && !busy && !spark.pending
  if (probingPins || !allowed()) return
  probingPins = true
  try {
    for (const p of pinnedOthers(lib)) {
      if (!allowed()) break
      if (!pinnedOthers(lib).includes(p)) continue
      const elapsed = Date.now() - (observed.get(p.id) || 0)
      if (elapsed >= 0 && elapsed < 30000 && serviceReports.has(p.id)) continue
      const data = await probeSaved(p)
      if (!pinnedOthers(lib).includes(p) || !allowed()) continue
      remember(p, data)
      refreshView()
    }
  } finally {
    probingPins = false
  }
}

async function scanFleet() {
  const page = view
  if (readingFleet || !['services', 'catalog'].includes(page)) return
  readingFleet = true
  serviceReports.clear()
  render()
  try {
    const pending = lib.profiles.slice()
    const worker = async () => {
      while (pending.length && view === page) {
        const p = pending.shift()
        const data = await probeSaved(p)
        if (view !== page || !lib.profiles.includes(p)) return
        remember(p, data)
        if (lib.active === p.id) report = data
        render()
      }
    }
    await Promise.all([worker(), worker()])
  } finally {
    readingFleet = false
    if (view === page) render()
  }
}

function connection() {
  if (isSpark(current())) return spark.show('connect')
  const p = current(),
    kinds = [
      [localKind(env.os), env.os === 'windows' ? 'Windows · WSL 2' : 'Linux · Docker'],
      ['ssh', 'SSH · Linux / DGX Spark'],
      ['endpoint', 'vLLM API'],
    ].filter((x) => x[0])
  const guidance =
    p.kind === 'endpoint'
      ? t(
          'Use HTTPS or local HTTP. Only /v1 is accepted as an optional path.',
          'HTTPS oder lokales HTTP verwenden. Als optionaler Pfad ist nur /v1 zulässig.',
        )
      : t(
          'One profile per connection and set of serving limits.',
          'Ein Profil pro Verbindung und Modellkonfiguration.',
        )
  return `${subtitle(text('connection'), guidance)}
    <form class="fields" id="settings">
    <div class="modelIntro">${field('name', t('Profile name', 'Profilname'), p.name, 'required maxlength="64"')}${select('kind', t('Connection type', 'Verbindungstyp'), p.kind, kinds)}<label><span>${t('Role', 'Aufgabe')}</span><select data-card-role>${roleOptions(
      t,
    )
      .map(([v, label]) => option(v, label, draftRole ?? cardFor(lib, p.id).role))
      .join('')}</select></label></div>
    ${
      p.kind === 'endpoint'
        ? `<div class="pair">${field('url', t('vLLM origin', 'vLLM-Adresse'), p.url, 'required type="url" autocomplete="off" placeholder="https://inference.example.org"')}
    ${field('token', t('Optional API key · this session only', 'API-Schlüssel · optional, nur für diese Sitzung'), '', 'type="password" maxlength="4096" autocomplete="off" placeholder="••••••••"')}</div>
    ${linkService(p)}`
        : `<div class="pair">
      ${
        p.kind === 'linux'
          ? `<label><span>Host</span><input disabled value="127.0.0.1"></label>`
          : field(
              'target',
              p.kind === 'ssh'
                ? t('Host or SSH config alias', 'Host oder SSH-Alias')
                : t('WSL distribution', 'WSL-Distribution'),
              p.target,
              `list="targets" autocomplete="off" ${p.kind === 'ssh' ? 'required placeholder="spark"' : 'placeholder="Default"'}`,
            )
      }
      ${field('port', t('Host port', 'Host-Port'), p.port, 'type="number" required min="1024" max="65535"')}</div>
    ${datalist('targets', p.kind === 'ssh' ? detected.aliases : detected.distros)}
    ${p.kind !== 'linux' ? button('detect', p.kind === 'ssh' ? t('Read local SSH aliases', 'Lokale SSH-Aliase lesen') : t('Find WSL distributions', 'WSL-Distributionen suchen'), 'refresh', 'small') : ''}
    ${notice(
      p.kind === 'ssh'
        ? t(
            'Use an existing OpenSSH host with a verified host key. Set the user and SSH port in your SSH config. Eclipse sends a one-shot Python helper over SSH.',
            'Bekannten OpenSSH-Host mit geprüftem Hostschlüssel verwenden. Benutzer und SSH-Port in der SSH-Konfiguration festlegen. Eclipse überträgt für jede Abfrage ein Python-Hilfsprogramm.',
          )
        : t(
            'Requires Python 3 and Docker on Linux with NVIDIA GPU support. WSL may wake up on a status check.',
            'Erfordert Python 3 und Docker unter Linux mit NVIDIA-GPU-Unterstützung. Eine Prüfung kann WSL aufwecken.',
          ),
    )}
    <div class="spread help"><span>${t('Select a model, context and memory limits', 'Modell, Kontext und Speicher festlegen')}</span>${button('runtime', text('runtime'), 'next', 'flat reverse')}</div>`
    }
    </form>${formFooter(p)}`
}
function runtime() {
  const p = current()
  const numeric = (key, label, min, max) =>
    field(key, label, p[key], `type="number" required min="${min}" max="${max}"`)
  return `${subtitle(text('runtime'), t('Limits apply on the next launch. Stop the active model before switching.', 'Änderungen gelten ab dem nächsten Start. Das aktive Modell vor dem Wechsel stoppen.'))}
    <form id="settings" class="fields">
    ${field('model', t('Model · Hugging Face ID', 'Modell · Hugging-Face-ID'), p.model, 'list="models" maxlength="193" placeholder="Qwen/Qwen3-0.6B" autocomplete="off"')}
    ${datalist('models', [...new Set([...(report?.cached || []), 'Qwen/Qwen3-0.6B', 'Qwen/Qwen3-4B', 'mistralai/Mistral-7B-Instruct-v0.3'])])}
    <div class="pair">${numeric('context', t('Context · tokens', 'Kontext · Tokens'), 512, 4194304)}
    ${numeric('parallel', t('Parallel sequences', 'Parallele Sequenzen'), 1, 512)}</div>
    <div class="pair">${numeric('gpu', t('GPU memory budget · %', 'GPU-Speicherbudget · %'), 10, 98)}
    ${numeric('offload', t('CPU offload · GiB (0 = off)', 'CPU-Offload · GiB (0 = aus)'), 0, 512)}</div>
    <div class="pair">${select('kv', 'KV cache', p.kv, [
      ['auto', 'Auto'],
      ['fp8', 'FP8'],
      ['fp8_e4m3', 'FP8 E4M3'],
      ['fp8_e5m2', 'FP8 E5M2'],
    ])}
    ${field('image', t('Docker image · tag or digest', 'Docker-Image · Tag oder Digest'), p.image, 'required spellcheck="false" list="images"')}</div>
    ${datalist('images', [defaultImage, 'vllm/vllm-openai:v0.35.0'])}
    ${notice((p.image === defaultImage ? versionTag + '  ·  ' : '') + t('Choose weight precision via model ID. CPU offload uses RAM. Only vllm/vllm-openai and nvcr.io/nvidia/vllm are allowed.', 'Gewichtspräzision über die Modell-ID wählen. CPU-Offload nutzt RAM. Erlaubt sind vllm/vllm-openai und nvcr.io/nvidia/vllm.'))}
    </form>${formFooter(p)}`
}
function assistantView() {
  const cli = assistant === 'claude' ? 'Claude Code' : 'Codex'
  const state = login
    ? login.installed
      ? login.signedIn
        ? t('CLI signed in', 'CLI angemeldet')
        : t('Sign-in not confirmed', 'Anmeldung nicht bestätigt')
      : t('CLI not found', 'CLI nicht gefunden')
    : t('Not checked', 'Ungeprüft')
  return `${subtitle(text('assistant'), t('Use your subscription through the official CLI. You approve its actions in your own terminal.', 'Nutze dein Abo über die offizielle CLI. Du bestätigst die Schritte im eigenen Terminal.'))}
    ${button('assisted', t('Find and add new connections', 'Neue Verbindungen erkennen und hinzufügen'), 'spark', 'assistCTA')}
    <div class="tabs">${button('codex', 'Codex', 'terminal', assistant === 'codex' ? 'active' : '')}${button('claude', 'Claude Code', 'terminal', assistant === 'claude' ? 'active' : '')}</div>
    <div class="spread account"><strong>${e(state)}</strong><div class="actions">${button('checkCli', t('Check CLI', 'CLI prüfen'), 'refresh', 'small')}${button('login', t('Sign in', 'Anmelden'), 'key', 'small')}</div></div>
    ${login && !login.installed ? notice(t('Install the official CLI and reopen Eclipse. ', 'Offizielle CLI installieren und Eclipse neu öffnen. ') + (assistant === 'codex' ? 'developers.openai.com/codex/cli' : 'code.claude.com/docs/en/setup')) : ''}
    <div class="spread sectiontitle"><h4>${t('Review the setup brief', 'Einrichtungsauftrag prüfen')}</h4>${button('copyBrief', t('Copy', 'Kopieren'), 'copy', 'flat small')}</div>
    <pre id="brief" tabindex="0">…</pre>
    ${notice(t('This brief includes your target and settings. The CLI may send it to the provider and use plan limits. Eclipse never reads your sign-in tokens.', 'Der Auftrag enthält Ziel und Einstellungen. Die CLI kann ihn an den Anbieter senden und dein Kontingent nutzen. Eclipse liest keine Anmeldetoken.'), 'lock')}
    <footer>${button('connection', t('Connection', 'Verbindung'), 'back', 'flat')}
    <div class="actions">${button('save', t('Save & check', 'Speichern & prüfen'), 'check', 'small')}
    ${button('setup', cli + t(' setup', ' starten'), 'spark', 'primary', login?.signedIn ? '' : 'disabled')}</div></footer>`
}
function appearance() {
  return spark.show('appearance')
}
function cardsContext() {
  return {
    lib,
    t,
    report,
    info,
    serviceReports,
    pending: spark.pending,
    decisions: tools.decisions,
    readingFleet,
    button,
    field,
    select,
  }
}
let editingCard = ''
let selectedId
async function storeCard(form) {
  const values = new FormData(form)
  const custom = values.get('model') === ':manual'
  const model = custom ? values.get('customId').trim() : values.get('model')
  if ((custom || model) && !displayId(model))
    return say(
      t('Enter a model name or an organization/model ID.', 'Modellname oder Organisation/Modell eingeben.'),
      true,
    )
  await save(
    setCard(lib, {
      profile: form.dataset.id,
      model,
      ...readOptions(values),
      role: values.get('role'),
      alias: values.get('alias').trim(),
      pinned: values.has('pinned'),
    }),
  )
  await tools.checkDecision(true)
  return go('catalog')
}
async function displayAction(payload) {
  if (view !== 'bar') return
  const next = toggleDisplay(lib, payload)
  if (next === lib) return
  await save(next)
  await place(false, payload !== 'pinned')
  render()
  checkPins()
}
async function openMenu(ev) {
  if (view !== 'bar' || dialog.open || dragging) return
  ev.preventDefault()
  try {
    await invoke('bar_menu', { options: menuOptions(cardsContext()) })
  } catch {
    await go('appearance')
  }
}
root.addEventListener('contextmenu', (ev) => openMenu(ev).catch(fail))
window.addEventListener('keydown', (ev) => {
  if (ev.key === 'ContextMenu' || (ev.key === 'F10' && ev.shiftKey)) openMenu(ev).catch(fail)
})
function compact() {
  if (isSpark(active())) return spark.show('strip')
  const p = active(),
    r = report || {},
    action = canControl(p, r)
  const model = describe(lib, p, report, t, tools.decisions)
  const showPicker = visibleChooser(lib)
  const sharedSlot = showPicker && represented(lib, p, model.card)
  const shared = sharedSlot && records(cardsContext()).find((m) => m.active)
  const relevant = !sharedSlot || shared?.profile.id === p.id
  const state = sharedSlot ? (shared ? t('Ready', 'Bereit') : t('Select', 'Wählen')) : model.status
  const confirmed = sharedSlot ? !!shared : model.confirmed
  const chips = [
    {
      role: group(model.role),
      html: `<button class="focusModel" data-act="overview" title="${e(model.detail)}"><strong>${e(model.name)}</strong><small>${e(names[p.kind])} · ${e(p.name)}</small></button>`,
    },
    ...pinSlots(cardsContext()),
  ]
  if (showPicker) {
    const item = { role: 'decision', html: decisionChip(cardsContext()) }
    if (sharedSlot) chips[0] = item
    else chips.push(item)
  }
  return `<div class="strip ${lib.sparkBar.compact ? 'dense' : 'wide'}">
    <div class="grip" data-drag title="${t('Drag to move', 'Zum Verschieben ziehen')}">${mark}<div><strong>Eclipse</strong><span class="pill ${confirmed ? 'good' : ''}"><b></b>${e(state)}</span></div></div>
    ${rail(chips, t)}
    ${lib.profiles.length > 1 ? mini('cycle', t('Next profile', 'Nächstes Profil'), 'next') : ''}
    ${lib.showLoad ? metric(t('Run / wait', 'Aktiv / wartet'), relevant ? (r.active ?? '—') + ' / ' + (r.waiting ?? '—') : '—', 'blue') : ''}
    ${lib.showGpu ? metric('GPU', relevant ? asPercent(r.gpu) : '—', 'gold') : ''}
    ${sharedSlot ? mini('overview', t('Open profile', 'Profil öffnen') + ' · ' + p.name, 'server') : mini(busy ? 'overview' : action || 'discover', action === 'stop' ? t('Stop', 'Stopp') : action === 'start' ? t('Start', 'Start') : t('Refresh', 'Prüfen'), busy ? 'refresh' : action === 'stop' ? 'stop' : action === 'start' ? 'play' : 'refresh', action === 'stop' ? 'danger' : action ? 'primary' : '')}
    ${mini('catalog', text('catalog'), 'cube')}${mini('appearance', text('appearance'), 'tune')}${mini('minimize', t('Minimize', 'Minimieren'), 'minus')}</div>`
}
let draftRole,
  draftKey,
  keyOrigin = '',
  agentBrief = ''
const place = (hidden = false, passive = false) =>
  invoke('layout', {
    bar: view === 'bar',
    monitor: lib.monitor,
    position: lib.position,
    pinned: lib.pinned,
    width: Math.min(
      1240,
      (isSpark(active())
        ? stripWidth(lib)
        : barWidth(lib) +
          66 +
          (visibleChooser(lib) && !represented(lib, active(), cardFor(lib, lib.active)) ? 192 : 0)) +
        pinLayout(lib).width,
    ),
    compact: lib.sparkBar.compact,
    hidden,
    passive,
  })
const save = (next) =>
  invoke('save_library', { library: next }).then(() => {
    lib = next
  })
const tools = createDesktopTools({
  t,
  invoke,
  render,
  choose,
  save,
  explain,
  refreshView,
  snapshot: () => ({
    lib,
    view,
    env,
    info,
    dragging,
    signedIn: login?.signedIn,
    working: busy || spark.pending,
  }),
  async installProfiles(count) {
    resetDraft()
    view = 'overview'
    request++
    checking = false
    render()
    spark.refreshTray()
    say(t('Added profiles', 'Profile hinzugefügt') + ' · ' + count)
    await inspect(true)
  },
})
const spark = createSpark({
  openDecisions,
  refreshDecision: () => tools.checkDecision(true),
  t,
  invoke,
  save,
  say,
  choose,
  inspect,
  go,
  render,
  place,
  fail,
  displayAction,
  snapshot: () => ({
    p: current(),
    active: active(),
    view,
    t,
    lib,
    info,
    env,
    detected,
    report,
    serviceReports,
    decisions: tools.decisions,
    mark,
    field,
    formFooter,
    notice,
    datalist,
    select,
    button,
    explain,
  }),
})
let importOnce = true
function newDraft(kind) {
  const next = blankProfile(kind, crypto.randomUUID())
  if (kind === 'spark' && env.sparkInstalled) next.sparkMode = 'supervisor'
  importOnce = true
  return next
}
async function displayInfo() {
  const data = await invoke('screens')
  const fingerprint = JSON.stringify(data.list)
  const changed = lastTopology && lastTopology !== fingerprint
  lastTopology = fingerprint
  info = data
  if (changed && !dragging) {
    await place(info.visible === false)
    spark.refreshTray()
    if (view === 'appearance') render()
  }
}
function render() {
  document.documentElement.lang = lib.language
  document.body.classList.toggle('compact', view === 'bar')
  const fade = view === 'bar' ? lib.sparkBar.transparency : 0
  document.documentElement.classList.toggle('glassBar', fade > 0)
  root.style.opacity = fade > 0 ? String((100 - Math.min(75, fade)) / 100) : ''
  if (view === 'bar') {
    root.innerHTML = compact()
    return
  }
  const page = {
    welcome,
    assisted: () => discoveryView({ t, lib, flow: tools.flow, assistant, login, button, notice }),
    catalog: () => catalog(cardsContext()),
    'edit-card': () =>
      editCard(
        cardsContext(),
        lib.profiles.find((p) => p.id === editingCard),
        selectedId,
      ),
    decisions: () => decisionView(cardsContext(), decisionFocus),
    updates: () => updateView({ t, env, updates: tools.updates, ...tools.companionState, button, notice }),
    overview: isSpark(active()) ? () => spark.show('dashboard') : overview,
    models: () => spark.show('editor'),
    trial: () => spark.show('trialView'),
    access: () => spark.show('access'),
    services: servicesPanel,
    connection,
    runtime,
    assistant: assistantView,
    appearance,
  }[view]()
  root.innerHTML =
    heading() +
    (['welcome', 'assisted'].includes(view)
      ? page
      : view === 'updates' && !active()
        ? `<main class="firstUpdates">${page}${button('back', t('Back', 'Zurück'), 'back', 'flat')}</main>`
        : `<div class="shell">${sidebar()}<main>${page}</main></div>`)
  if (view === 'edit-card') {
    const form = $('#cardForm')
    decisionForm(
      form,
      lib,
      lib.profiles.find((p) => p.id === form.dataset.id),
    )
  }
  if (view === 'assistant') {
    agentBrief = ''
    invoke('setup_brief', { profile: current() })
      .then((message) => {
        if ($('#brief')) {
          $('#brief').textContent = message
          agentBrief = message
        }
      })
      .catch((error) => {
        if ($('#brief')) $('#brief').textContent = explain(error)
      })
  }
}
function refreshView() {
  if (dialog.open || dragging) return
  if (isSpark(active()) || ['catalog', 'decisions', 'appearance'].includes(view)) {
    if (['overview', 'bar', 'models', 'access', 'trial', 'decisions', 'catalog'].includes(view)) {
      if (view === 'trial' && (document.activeElement?.tagName === 'TEXTAREA' || spark.pending === 'trial'))
        return
      if (view !== 'bar' && ['INPUT', 'SELECT'].includes(document.activeElement?.tagName)) return
      const top = $('main')?.scrollTop
      const selected = document.activeElement?.closest('button[data-act]')
      const key = selected?.dataset
      render()
      if (top && $('main')) $('main').scrollTop = top
      if (key) {
        const old = [...root.querySelectorAll('button[data-act]')].find((b) =>
          ['act', 'value', 'field'].every((k) => key[k] === b.dataset[k]),
        )
        old?.focus({ preventScroll: true })
      }
    }
  } else if (['overview', 'bar'].includes(view)) render()
}
function collect() {
  const form = $('#settings')
  if (!form || !draft) return true
  if (!form.reportValidity()) return false
  if ($('#spImport')) importOnce = $('#spImport').checked
  for (const field of form.elements) {
    if (!field.name || field.disabled || field.name === 'controller') continue
    if (field.name === 'token') {
      if (field.value) {
        draftKey = field.value.trim()
        keyOrigin = draft.url
      }
      continue
    }
    const value = field.type === 'number' ? field.valueAsNumber : field.value.trim()
    if (field.name === 'url' && draft.url !== value) {
      draftKey = undefined
      keyOrigin = ''
    }
    draft[field.name] = value
  }
  return true
}
function resetDraft() {
  draftRole = undefined
  foundServices = []
  apiOnlyChosen = false
  draft = null
  draftKey = undefined
  keyOrigin = ''
  login = null
  agentBrief = ''
}
async function go(next) {
  const wasBar = view === 'bar'
  if (next === 'assistant' && current()?.kind === 'endpoint' && !current().controller) next = 'assisted'
  if (next === 'assisted') {
    if (spark.pending) return say(explain('busy'), true)
    if (!collect()) return
    login = null
    view = next
    render()
    return doAgent('checkCli')
  }
  if (next === 'welcome') {
    startKind =
      !lib.profiles.some(isSpark) && env.os === 'windows' && (env.sparkInstalled || spark.device.n1x)
        ? 'spark'
        : localKind(env.os) || 'ssh'
    resetDraft()
  }
  if (['runtime', 'assistant', 'connection'].includes(next)) {
    if (!collect()) return
    if (!draft) {
      draft = { ...active() }
      apiOnlyChosen = draft.kind === 'endpoint' && !draft.controller
    }
    if (next === 'assistant' && draft.kind === 'endpoint' && !draft.controller) next = 'connection'
  } else if (!['welcome', 'updates'].includes(next)) {
    if (!active()) return
    resetDraft()
  }
  view = next
  if (view === 'bar' && !$('#notice').classList.contains('error')) $('#notice').hidden = true
  if (wasBar !== (view === 'bar')) {
    await save({ ...lib, bar: view === 'bar' })
    await place()
  }
  render()
  if (view === 'bar') checkPins()
  if (view === 'updates') void tools.companion('status')
}
async function inspect(full = false) {
  const p = active()
  if (!p || busy || (!full && checking)) return
  const serial = ++request
  checking = true
  if (full && !isSpark(p)) refreshView()
  const key = sessionKeys.get(p.id)
  const token = p.kind === 'endpoint' && key && key.url === p.url ? key.token : ''
  try {
    if (isSpark(p)) {
      const [data] = await Promise.all([spark.call(p, full ? 'info' : 'probe'), spark.detect()])
      if (serial !== request) return
      if (!data?.state) throw 'protocol'
      const first = !report
      report = data
      if (first && view !== 'trial') spark.select(family(data.variant) || Q)
      return
    }
    const data = await invoke('operate', { profile: p, action: full ? 'discover' : 'probe', token })
    if (serial !== request) return
    if (
      !data ||
      typeof data !== 'object' ||
      !Array.isArray(data.models) ||
      !data.models.every((x) => typeof x === 'string') ||
      (data.cached && (!Array.isArray(data.cached) || !data.cached.every((x) => typeof x === 'string')))
    )
      throw 'protocol'
    report = {
      ...(full ? {} : { cached: report?.cached, arch: report?.arch, docker: report?.docker }),
      ...data,
    }
  } catch (err) {
    if (serial === request) report = { state: 'offline', error: String(err) }
  } finally {
    if (serial === request) {
      checking = false
      if (isSpark(p)) {
        spark.refreshTray()
        spark.renew()
      }
      refreshView()
    }
  }
}
async function activate(id) {
  if (busy || spark.pending) {
    render()
    return say(t('Wait for the current operation.', 'Aktuellen Vorgang abwarten.'))
  }
  if (!lib.profiles.some((p) => p.id === id)) return
  if (active() && report) remember(active(), report)
  spark.reset()
  await save({ ...lib, active: id })
  report = null
  checking = false
  request++
  resetDraft()
  if (view !== 'bar') view = 'overview'
  else {
    await place()
    checkPins()
  }
  spark.refreshTray()
  render()
  await inspect(true)
}
async function storeProfile() {
  if (!collect() || !draft) return
  if (draft.controller && !draft.service) throw 'service'
  const old = lib.profiles.find((p) => p.id === draft.id)
  if (spark.pending) throw 'busy'
  if (
    isSpark(old) &&
    (old.sparkMode !== draft.sparkMode || old.target !== draft.target) &&
    (!report || report.error || report.desired === 'on' || report.preparing)
  )
    throw t(
      'Stop the previous service before changing hosts.',
      'Vor dem Wechsel den bisherigen Dienst stoppen.',
    )
  if (
    old &&
    old.kind !== 'endpoint' &&
    canControl(old, report) === 'stop' &&
    ['kind', 'target', 'port'].some((k) => old[k] !== draft[k])
  ) {
    throw t(
      'Stop the managed container before moving the profile.',
      'Vor dem Verschieben des Profils den verwalteten Container stoppen.',
    )
  }
  if (draft.kind === 'endpoint') {
    if (!draft.controller || draft.controller === 'linux') draft.target = ''
    if (old?.url !== draft.url) sessionKeys.delete(draft.id)
  } else {
    draft.url = ''
    sessionKeys.delete(draft.id)
  }
  let next = upsert(lib, draft)
  if (!isSpark(draft)) {
    const card = cardFor(lib, draft.id)
    const moved = old && ['kind', 'target', 'url', 'port', 'model'].some((k) => old[k] !== draft[k])
    next = setCard(next, {
      ...card,
      role: draftRole ?? card.role,
      model: moved ? '' : card.model,
      pinned: moved ? false : card.pinned,
    })
    serviceReports.delete(draft.id)
  }
  if (!old && draft.sparkMode === 'supervisor' && importOnce) next = await spark.adopt(next)
  await save(next)
  await tools.checkDecision(true)
  spark.reset()
  spark.refreshTray()
  if (draftKey && draft.url && draft.url === keyOrigin)
    sessionKeys.set(draft.id, { url: draft.url, token: draftKey })
  resetDraft()
  view = 'overview'
  report = null
  checking = false
  request++
  render()
  await inspect(true)
}
async function manage(action) {
  const p = active()
  if (busy || canControl(p, report) !== (action === 'restart' ? 'stop' : action)) return
  if (view === 'bar') await go('overview')
  const start = action === 'start'
  const verb = start
    ? t('Start', 'Starten')
    : action === 'restart'
      ? t('Restart', 'Neu starten')
      : t('Stop', 'Stoppen')
  const question = p.controller ? `${verb} · ${p.service}?` : `${verb} · ${p.name}?`
  const warning = start
    ? t('This service can allocate GPU memory.', 'Dieser Dienst kann GPU-Speicher belegen.')
    : t('Active requests can be interrupted.', 'Laufende Anfragen können abbrechen.')
  const detail = p.controller
    ? `${warning}\n\n${p.serviceType} · ${p.service}\n${p.target || p.controller}  →  ${p.url}`
    : start
      ? t(
          'This can download a Docker image and model weights. The service binds to loopback.',
          'Dies kann ein Docker-Image und Modellgewichte herunterladen. Der Dienst bindet an Loopback.',
        ) + `\n\n${p.model}\n${promptTarget(p)} · ${p.port} · ${p.context} tokens · ${p.gpu}% GPU\n${p.image}`
      : warning + '\n' + p.name
  if (!(await choose(question, detail, verb, !start))) return
  if (active()?.id !== p.id) return
  busy = action
  request++
  checking = false
  render()
  try {
    await invoke('operate', { profile: p, action, token: '' })
  } finally {
    busy = ''
    await Promise.all([tools.checkDecision(true), inspect(true)])
  }
}
async function doAgent(action) {
  if (!collect()) return
  const provider = assistant
  if (action === 'checkCli') {
    login = null
    say(t('Checking the local CLI…', 'Lokale CLI wird geprüft…'))
    const status = await invoke('assistant_status', { agent: provider })
    if (provider === assistant && ['assistant', 'assisted'].includes(view)) {
      login = status
      render()
      $('#notice').hidden = true
    }
    return
  }
  if (action === 'setup') {
    const preview = await invoke('setup_brief', { profile: current() })
    if (!agentBrief || preview !== agentBrief)
      throw t('Review the updated setup brief.', 'Aktualisierten Auftrag prüfen.')
    if (
      !login?.signedIn ||
      !(await choose(
        t('Open an interactive setup session?', 'Interaktive Einrichtung starten?'),
        t(
          'Your CLI may share the displayed brief with its provider. Review all proposed commands in the terminal.',
          'Deine CLI kann den angezeigten Auftrag an den Anbieter senden. Prüfe die Befehle im Terminal.',
        ),
        t('Open terminal', 'Terminal öffnen'),
      ))
    )
      return
  }
  await invoke('assistant_open', { profile: view === 'assisted' ? null : current(), agent: provider, action })
  say(t('Continue in the terminal, then check again.', 'Im Terminal fortfahren und danach erneut prüfen.'))
}
let decisionFocus = ''
async function openDecisions(id = '') {
  decisionFocus = id
  await go('decisions')
  await tools.checkDecision()
}
async function handleDecision(action, id) {
  if (action === 'decision-open') return openDecisions(id)
  const ctx = cardsContext()
  const items = records(ctx)
  if (action === 'decision-refresh') {
    const p = focusedChoice(items, decisionFocus)?.profile
    if (!p) return tools.checkDecision()
    if (p.id === lib.active) return Promise.all([tools.checkDecision(), inspect(true)])
    const [data] = await Promise.all([probeSaved(p), tools.checkDecision()])
    if (lib.profiles.includes(p) && p.id !== lib.active) {
      remember(p, data)
      refreshView()
    }
    return
  }
  const model = items.find((m) => m.id === id)
  const prior = items.find((m) => m.selected)
  if (!model || tools.decisions.busy || spark.pending) throw 'decision_busy'
  if (action === 'decision-options') {
    if (model.id === D) {
      if (active()?.id !== model.profile.id) await activate(model.profile.id)
      if (active()?.id === model.profile.id) return spark.handle('model', { dataset: { value: D } })
      return
    }
    editingCard = id
    selectedId = undefined
    return go('edit-card')
  }
  const op = action.slice('decision-'.length)
  if (!['use', 'start', 'stop', 'disconnect'].includes(op)) return
  const activateModel = ['start', 'use'].includes(op)
  const switching = activateModel && prior && prior.id !== id
  const nvidia = items.find((m) => m.id === D)
  const host = nvidia?.profile
  const chat = host && (host.id === lib.active ? report : serviceReports.get(host.id))
  const pairing =
    ((model.id === D && (op === 'start' || op === 'stop')) ||
      (switching && prior.id === D && tools.decisions.started)) &&
    chat?.desired === 'on' &&
    chat.variant !== D
  const warnings = []
  if (!isSpark(model.profile) && op === 'start') {
    const p = model.profile
    warnings.push(
      p.controller
        ? t('Start the linked service', 'Verknüpften Dienst starten') + ' · ' + p.name + ' · ' + p.service
        : t(
            'The saved host may download a Docker image and model weights.',
            'Der gespeicherte Host kann ein Docker-Image und Modellgewichte herunterladen.',
          ) +
            ' ' +
            p.name +
            ' · ' +
            p.model,
    )
  }
  if (switching)
    warnings.push(
      tools.decisions.started && [C, D].includes(prior.id)
        ? t(
            'Eclipse will stop the previous decision service.',
            'Eclipse beendet den bisherigen Entscheidungsdienst.',
          )
        : t(
            'Only the client connection will move. The previous service stays on.',
            'Nur die Clientverbindung wechselt. Der bisherige Dienst bleibt an.',
          ),
    )
  if (pairing)
    warnings.push(
      t(
        'Changing the NVIDIA partner may reload your current chat. Its settings are preserved.',
        'Beim Ändern der NVIDIA-Kopplung kann dein Chat neu laden. Seine Einstellungen bleiben erhalten.',
      ),
    )
  const cancelRetry = op === 'disconnect' && model.phase === 'reconnecting'
  if (op === 'stop' || switching || (op === 'disconnect' && !cancelRetry))
    warnings.push(
      t('Current client requests may be interrupted.', 'Laufende Clientanfragen können abbrechen.'),
    )
  if (cancelRetry)
    warnings.push(
      t(
        'Automatic reconnection will stop. Select Use to share this model again.',
        'Die automatische Wiederverbindung endet. Mit „Nutzen“ kannst du das Modell wieder freigeben.',
      ),
    )
  else if (op === 'disconnect') warnings.push(t('The service will keep running.', 'Der Dienst läuft weiter.'))
  if (
    warnings.length &&
    !(await choose(
      (switching
        ? t('Switch to ', 'Wechseln zu ')
        : op === 'stop'
          ? t('Stop ', 'Stoppen · ')
          : op === 'disconnect'
            ? t('Disconnect ', 'Clients trennen · ')
            : t('Start ', 'Starten · ')) +
        model.name +
        '?',
      warnings.join(' '),
      switching
        ? t('Switch', 'Wechseln')
        : op === 'stop'
          ? t('Stop', 'Stopp')
          : op === 'disconnect'
            ? t('Disconnect', 'Trennen')
            : t('Continue', 'Weiter'),
      op === 'stop',
    ))
  )
    return
  const request = { operation: op, id, previous: ctx.decisions?.selected || null, confirmPair: !!pairing }
  const secret = sessionKeys.get(model.profile.id)
  if (
    activateModel &&
    !isSpark(model.profile) &&
    model.auth === 'env' &&
    secret &&
    secret.url === model.profile.url
  ) {
    request.token = secret.token
    request.origin = secret.url
  }
  if (activateModel && !model.profile.controller && model.profile.kind === 'endpoint' && op === 'start')
    throw 'read_only'
  try {
    await tools.changeDecision(request)
    decisionFocus = id
    const response = tools.decisions
    if (activateModel && response.active !== id && !response.starting) throw 'not_ready'
    if (view === 'bar') await place(false, true)
  } finally {
    await inspect(true)
    refreshView()
    spark.refreshTray()
  }
}

async function handle(action, button) {
  if (!action || !button || button.disabled || dialog.open) return
  if (action === 'hide' || action === 'minimize') {
    if (action === 'hide') await spark.refreshTray()
    if (spark.tray) return win.hide().catch(() => win.minimize())
    return win.minimize()
  }
  if (busy && action !== 'language')
    return say(t('Wait for the current operation.', 'Aktuellen Vorgang abwarten.'))
  if (tools.decisions.busy && action !== 'language')
    return say(explain('decision_busy'), true)
  if (action.startsWith('decision-')) return handleDecision(action, button.dataset.value)
  if (action.startsWith('sp-')) return spark.handle(action.slice(3), button)
  if (action.startsWith('update-')) return tools.update(action.slice(7), button.dataset.value)
  if (action === 'select-updater') return tools.selectUpdater(button.dataset.value)
  if (action.startsWith('companion-')) return tools.companion(action.slice(10))
  switch (action) {
    case 'begin-connections':
      return tools.launch(assistant)
    case 'read-connections':
      return tools.readReply()
    case 'accept-connections':
      return tools.accept()
    case 'cancel-connections':
      await tools.finish()
      return go('welcome')
    case 'discover-back':
      if (tools.flow.starting) return
      if (draft) {
        view = 'connection'
        return render()
      }
      return go('welcome')
    case 'catalog-check':
      return scanFleet()
    case 'catalog':
      return go('catalog')
    case 'edit-card':
      editingCard = button.dataset.value
      selectedId = undefined
      if (lib.profiles.some((p) => p.id === editingCard && !isSpark(p))) return go('edit-card')
      return
    case 'use-profile':
      return activate(button.dataset.value)
    case 'catalog-spark': {
      const p = lib.profiles.find(isSpark)
      if (!p || busy || spark.pending) return
      if (p.id !== lib.active) await activate(p.id)
      if (active()?.id === p.id) return spark.handle('model', button)
      return
    }
    case 'toggle-card': {
      const next = toggleDisplay(lib, 'visible:' + button.dataset.value)
      if (next !== lib) await save(next)
      return refreshView()
    }
    case 'decisions':
      return openDecisions()
    case 'language':
      if (!collect()) return
      lib.language = lib.language === 'en' ? 'de' : 'en'
      if (active() && !broken) await save(lib)
      spark.refreshTray()
      return render()
    case 'quit':
      return invoke('quit')
    case 'pick':
      startKind = button.dataset.value
      return render()
    case 'attach': {
      const p = active()
      if (!p || p.kind === 'endpoint') return
      resetDraft()
      // Preserve the managed profile. A remote host may need an SSH tunnel
      // or a gateway, so never guess a public address from its alias.
      draft = {
        ...blankProfile('endpoint', crypto.randomUUID()),
        name: p.name,
        controller: p.kind,
        target: p.target,
        serviceType: 'docker',
        url: p.kind === 'ssh' ? '' : `http://127.0.0.1:${p.port}`,
      }
      return go('connection')
    }
    case 'continue':
      resetDraft()
      draft = newDraft(startKind)
      return go('connection')
    case 'back':
    case 'add':
      return go('welcome')
    case 'save':
      return storeProfile()
    case 'detect':
      if (!draft) return
      detected = await invoke('targets')
      if (view === 'connection' && draft && button.isConnected && $('[name=target]')) {
        const entries =
          isSpark(draft) || (draft.controller || draft.kind) === 'wsl' ? detected.distros : detected.aliases
        if (entries.length === 1 && !$('[name=target]').value) {
          $('[name=target]').value = entries[0]
          $('[name=target]').dispatchEvent(new Event('input', { bubbles: true }))
        }
        $('#targets').innerHTML = entries.map((a) => `<option value="${e(a)}"></option>`).join('')
        say(
          entries.length
            ? t('Available targets: ', 'Verfügbare Ziele: ') + entries.length
            : t(
                'No local entries. Enter the target manually.',
                'Keine lokalen Einträge. Ziel manuell eintragen.',
              ),
        )
      }
      return
    case 'delete':
      if (spark.pending) throw 'busy'
      if (
        active()?.sparkMode === 'standalone' &&
        (!report || report.error || report.desired === 'on' || report.preparing)
      )
        throw t('Stop the local service first.', 'Lokalen Dienst zuerst stoppen.')
      if (active().kind !== 'endpoint' && canControl(active(), report) === 'stop')
        throw t('Stop this managed container first.', 'Verwalteten Container zuerst stoppen.')
      if (
        await choose(
          t('Remove this profile?', 'Profil entfernen?'),
          t(
            'Only this saved connection will be removed.',
            'Nur diese gespeicherte Verbindung wird entfernt.',
          ),
          t('Remove', 'Entfernen'),
          true,
        )
      ) {
        const profiles = lib.profiles.filter((p) => p.id !== lib.active)
        const id = lib.active
        await save({
          ...lib,
          profiles,
          active: profiles[0]?.id || '',
          cards: (lib.cards || []).filter((c) => c.profile !== id),
        })
        serviceReports.delete(id)
        sessionKeys.delete(id)
        await tools.checkDecision(true)
        spark.reset()
        spark.refreshTray()
        report = null
        checking = false
        request++
        if (active()) return activate(lib.active)
        return go('welcome')
      }
      return
    case 'findServices': {
      if (!collect()) return
      const target = draft.target
      button.disabled = true
      try {
        const result = await invoke('operate', { profile: draft, action: 'list', token: '' })
        if (view !== 'connection' || !button.isConnected) return
        if (($('[name=target]')?.value.trim() || '') !== target) return
        foundServices = Array.isArray(result.services) ? result.services.slice(0, 64) : []
        if (!foundServices.length)
          say(
            t(
              'No matching vLLM services. Check the manager or enter the name.',
              'Keine passenden vLLM-Dienste. Diensttyp prüfen oder Namen eintragen.',
            ),
          )
        render()
      } finally {
        button.disabled = false
      }
      return
    }
    case 'pickService': {
      if (!collect() || !foundServices[Number(button.dataset.value)]) return
      draft.service = foundServices[Number(button.dataset.value)].name
      foundServices = []
      render()
      return
    }
    case 'pickProfile':
      return activate(lib.profiles[Number(button.dataset.value)].id)
    case 'scanFleet':
      return scanFleet()
    case 'fleetAction': {
      const p = lib.profiles[Number(button.dataset.index)],
        desired = button.dataset.value
      await activate(p.id)
      if (desired !== 'overview' && active()?.id === p.id && view === 'overview') await manage(desired)
      return
    }
    case 'selectModel': {
      const models = [...new Set([...(report?.models || []), ...(report?.cached || [])])]
      const id = models[Number(button.dataset.value)]
      if (active()?.kind === 'endpoint') {
        if (!displayId(id)) throw 'model'
        editingCard = active().id
        selectedId = id
        return go('edit-card')
      }
      if (!id || !/^[-A-Za-z0-9._]+\/[-A-Za-z0-9._]+$/.test(id)) throw 'model'
      draft = { ...active(), model: id }
      return go('runtime')
    }
    case 'codex':
    case 'claude':
      assistant = action
      login = null
      if (view === 'assisted') {
        render()
        return doAgent('checkCli')
      }
      return render()
    case 'login':
    case 'setup':
    case 'checkCli':
      return doAgent(action)
    case 'copyBrief':
    case 'tunnel': {
      const p = active()
      const value =
        action === 'copyBrief'
          ? agentBrief
          : `ssh -N -o StrictHostKeyChecking=yes -o ExitOnForwardFailure=yes -o ForwardAgent=no -L 127.0.0.1:${p.port}:127.0.0.1:${p.port} -- ${p.target}`
      if (value) {
        await navigator.clipboard.writeText(value)
        say(t('Copied', 'Kopiert'))
      }
      return
    }
    case 'center':
      await save({ ...lib, position: 0.5 })
      return say(t('Bar centered', 'Leiste zentriert'))
    case 'restart':
    case 'start':
    case 'stop':
      return manage(action)
    case 'discover':
      return inspect(true)
    case 'cycle':
      return activate(
        lib.profiles[(lib.profiles.findIndex((p) => p.id === lib.active) + 1) % lib.profiles.length].id,
      )
    case 'trial':
      if (!['models', 'trial'].includes(view) && report?.variant) spark.select(family(report.variant))
      return go('trial')
    case 'models':
    case 'access':
    case 'services':
    case 'assisted':
    case 'updates':
    case 'bar':
    case 'overview':
    case 'appearance':
    case 'connection':
    case 'runtime':
    case 'assistant':
      return go(action)
  }
}
function fail(err) {
  say(explain(String(err)), true)
}
root.addEventListener('click', (ev) => {
  const button = ev.target.closest('button[data-act]')
  if (button) handle(button.dataset.act, button).catch(fail)
})
root.addEventListener('submit', (ev) => {
  ev.preventDefault()
  if (ev.target.id === 'cardForm') return storeCard(ev.target).catch(fail)
  storeProfile().catch(fail)
})
root.addEventListener('input', (ev) => {
  if (ev.target.form?.id === 'cardForm' && ev.target.name === 'customId') {
    const form = ev.target.form
    decisionForm(
      form,
      lib,
      lib.profiles.find((p) => p.id === form.dataset.id),
    )
  }
  if (ev.target.id === 'connection-request') tools.flow.description = ev.target.value
  spark.input(ev.target)
  if (ev.target.name === 'target' && draft?.controller) {
    foundServices = []
    draft.service = ''
    const form = ev.target.form
    form.elements.service.value = ''
    form.querySelector('#services')?.replaceChildren()
    form.querySelector('.inventory')?.remove()
  }
  if (ev.target.name === 'url') {
    // Never carry an unsubmitted bearer token over to a different origin.
    const token = ev.target.form?.elements.namedItem('token')
    if (token) token.value = ''
    draftKey = undefined
    keyOrigin = ''
  }
})
root.addEventListener('change', (ev) => {
  const f = ev.target
  if (f.form?.id === 'cardForm' && ['role', 'decisionProtocol', 'model', 'customId'].includes(f.name))
    decisionForm(
      f.form,
      lib,
      lib.profiles.find((p) => p.id === f.form.dataset.id),
    )
  if (f.form?.id === 'cardForm' && (f.name === 'model' || f.name === 'customId')) {
    const form = f.form
    const manual = form.elements.model.value === ':manual'
    const input = form.elements.customId
    input.parentElement.hidden = !manual
    input.disabled = !manual
    const selected = manual ? input.value.trim() : form.elements.model.value
    const id = selected || form.dataset.defaultId
    const p = lib.profiles.find((item) => item.id === form.dataset.id)
    const role =
      p && selected && selected === cardFor(lib, p.id).model
        ? describe(lib, p, null, t, tools.decisions).automatic
        : inferRole(id)
    form.elements.role.options[0].textContent = roles(t).auto + ' · ' + roles(t)[role]
    form.elements.alias.placeholder = id.split('/').pop() || form.dataset.profile
    return
  }
  if (f.dataset.cardRole !== undefined) draftRole = f.value
  if (f.id === 'active') activate(f.value).catch(fail)
  if (f.name === 'kind' && draft) {
    const oldName = $('[name=name]').value
    foundServices = []
    apiOnlyChosen = false
    draft = {
      ...draft,
      name: oldName,
      kind: f.value,
      controller: null,
      service: '',
      serviceType: '',
      target: '',
      url: f.value === 'endpoint' ? 'http://127.0.0.1:8000' : '',
    }
    draftKey = undefined
    keyOrigin = ''
    render()
  }
  if (draft && ['controller', 'serviceType'].includes(f.name)) {
    const ctrl = f.name === 'controller' ? (f.value === 'api' ? null : f.value) : draft.controller
    apiOnlyChosen = !ctrl
    const form = f.form
    draft.name = form.elements.name.value
    draft.url = form.elements.url.value.trim()
    if (form.elements.token.value) {
      draftKey = form.elements.token.value.trim()
      keyOrigin = draft.url
    }
    draft.target = f.name === 'controller' ? '' : form.elements.target?.value.trim() || ''
    draft.controller = ctrl || null
    draft.serviceType = ctrl ? (f.name === 'controller' ? 'docker' : f.value) : ''
    draft.service = ''
    foundServices = []
    render()
  }
  if (f.dataset.pref) return spark.preference(f).catch(fail)
  if (f.form?.id === 'appearance')
    save({ ...lib, [f.name]: f.type === 'checkbox' ? f.checked : f.value }).catch(fail)
})
root.addEventListener('mousedown', async (ev) => {
  if (ev.button !== 0 || !ev.target.closest('[data-drag]')) return
  dragging = true
  try {
    await win.startDragging()
    let last = '',
      stable = 0
    for (let n = 0; n < 150; n++) {
      await new Promise((resolve) => setTimeout(resolve, 130))
      const here = await invoke('screens')
      const signature = JSON.stringify([here.monitor, here.position])
      stable = signature === last ? stable + 1 : 0
      last = signature
      if (stable >= 3 && n > 4 && here.monitor && view === 'bar') {
        await save({ ...lib, monitor: here.monitor, position: here.position })
        spark.refreshTray()
        await place()
        break
      }
    }
  } catch (err) {
    fail(err)
  } finally {
    dragging = false
  }
})
async function init() {
  env = await invoke('read_library')
  lib = env.library || lib
  await tools.update('startup')
  if (tools.updates.installing) return
  lib.sparkBar ||= blankLibrary(lib.language).sparkBar
  const legacy = lib.sparkBar.hidden
  if (legacy.includes('skyuse') || legacy.includes(D)) {
    lib.sparkBar.hidden = legacy.filter((k) => k !== D && k !== 'skyuse')
    if (legacy.includes('skyuse') && legacy.includes(D) && !legacy.includes('decisions'))
      lib.sparkBar.hidden.push('decisions')
  }
  await spark.listen()
  if (!active() && env.os === 'windows') await spark.detect()
  startKind =
    env.os === 'windows' && (env.sparkInstalled || spark.device.n1x) ? 'spark' : localKind(env.os) || 'ssh'
  view = active() ? (lib.bar ? 'bar' : 'overview') : 'welcome'
  if (!active() && (env.target === 'assisted' || (!env.target && env.assistant))) {
    if (env.language) lib.language = env.language === '1031' ? 'de' : 'en'
    assistant = env.assistant || 'codex'
    view = 'assisted'
  } else if (
    !active() &&
    env.target &&
    ['ssh', localKind(env.os), 'endpoint', ...(env.os === 'windows' ? ['spark'] : [])].includes(env.target)
  ) {
    if (env.language) lib.language = env.language === '1031' ? 'de' : 'en'
    assistant = env.assistant || 'codex'
    startKind = env.target
    draft = newDraft(startKind)
    view = 'connection'
  }
  await displayInfo()
  const requested = env.profilesRequested || spark.profilesRequested
  if (requested && active()) view = isSpark(active()) ? 'models' : 'overview'
  else if (env.barRequested && active()) view = 'bar'
  render()
  await spark.refreshTray()
  const quiet = env.trayRequested || (env.startup && lib.sparkBar.minimized)
  await place(Boolean(active() && !requested && quiet && spark.tray))
  if (active()) inspect(true)
  checkPins()
  setInterval(checkPins, 5000)
  if (view === 'assisted') doAgent('checkCli').catch(fail)
  tools.checkDecision().catch(() => {})
  tools.watch()
  let last = Date.now()
  setInterval(() => {
    const n1x = isSpark(active())
    const interval = n1x
      ? info.visible === false
        ? 8000
        : active().sparkMode === 'standalone'
          ? 4500
          : 2500
      : 10000
    if (Date.now() - last < interval) return
    if (!checking && !busy && active() && (n1x || ['overview', 'bar'].includes(view))) {
      last = Date.now()
      inspect()
    }
  }, 500)
  setInterval(() => displayInfo().catch(() => {}), 2200)
}
init().catch(async (err) => {
  broken = true
  root.innerHTML = `<main>${mark}<h2>Eclipse</h2><p>${e(explain(err))}</p>${button('quit', 'Close', 'close')}</main>`
  await place()
})
