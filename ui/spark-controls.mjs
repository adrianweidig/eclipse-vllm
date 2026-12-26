import { localClef } from './decisions.mjs'
import { toggleDisplay } from './model-cards.mjs'
import * as components from './spark-view.mjs'
import {
  Q,
  M,
  D,
  SHORT,
  variantFor,
  families,
  family,
  names,
  saved,
  ready,
  inUse,
  optional,
  importBar,
  defaults,
  adjust,
  needsFiles,
  changed,
  isSpark,
} from './spark.mjs'

export function sparkError(code, t) {
  const messages = {
    spark_profile: t(
      'Use one local RTX Spark profile and a valid WSL distribution.',
      'Ein lokales RTX-Spark-Profil und eine gültige WSL-Distribution verwenden.',
    ),
    spark_space: t('Insufficient free space on the WSL disk.', 'Zu wenig Platz im WSL-Dateisystem.'),
    spark_path: t(
      'Use a regular WSL user with a private Linux home directory.',
      'Einen normalen WSL-Benutzer mit privatem Linux-Home-Verzeichnis verwenden.',
    ),
    spark_state: t('Check the local model settings in WSL.', 'Lokale Modelleinstellungen in WSL prüfen.'),
    spark_hardware: t(
      'Check N1X, NVIDIA container support and the GPU memory budget.',
      'N1X, NVIDIA-Containerzugriff und GPU-Speicher prüfen.',
    ),
    spark_download: t(
      'Download interrupted. Select Prepare to resume.',
      'Download unterbrochen. Zum Fortsetzen erneut vorbereiten.',
    ),
    spark_integrity: t(
      'Verification failed. The downloaded files cannot be used.',
      'Prüfung fehlgeschlagen. Die Dateien werden nicht verwendet.',
    ),
    spark_image: t(
      'Check access to the pinned ARM64 container image.',
      'Zugriff auf das festgelegte ARM64-Image prüfen.',
    ),
    spark_prepare: t('Prepare the required models first.', 'Benötigte Modelle zuerst vorbereiten.'),
    spark_cancelled: t('Preparation cancelled.', 'Vorbereitung abgebrochen.'),
    spark_port: t(
      'The local port is in use. Check existing services.',
      'Lokaler Port belegt. Bestehende Dienste prüfen.',
    ),
    spark_start: t(
      'Launch failed. Check WSL, Docker and available GPU memory.',
      'Start fehlgeschlagen. WSL, Docker und freien GPU-Speicher prüfen.',
    ),
    spark_stop: t('Check the container state in WSL.', 'Containerstatus in WSL prüfen.'),
    spark_timeout: t(
      'Loading took too long. Check the models before retrying.',
      'Zeitlimit erreicht. Modellstatus vor erneutem Start prüfen.',
    ),
    spark_key: t('Check the local API key and service.', 'Lokalen API-Schlüssel und Dienst prüfen.'),
    spark_offline: t('The selected model is unavailable.', 'Das gewählte Modell ist nicht erreichbar.'),
    spark_trial: t('Check the test inputs and token budget.', 'Testeingaben und Tokenlimit prüfen.'),
    no_text: t(
      'No visible text received. Try a shorter prompt.',
      'Kein sichtbarer Text erhalten. Kürzere Frage versuchen.',
    ),
    not_ready: t('The selected model is not ready yet.', 'Das gewählte Modell ist noch nicht bereit.'),
    active: t(
      'A launch is already pending or a reload is required.',
      'Ein Start läuft bereits oder erneutes Laden ist nötig.',
    ),
    gaming: t('Resume from gaming mode first.', 'Zuerst die Gaming-Pause beenden.'),
    clipboard: t('Clipboard unavailable. Try again.', 'Zwischenablage nicht verfügbar. Erneut versuchen.'),
    display: t('Window or display unavailable.', 'Fenster oder Bildschirm nicht verfügbar.'),
  }
  return Object.hasOwn(messages, code) ? messages[code] : null
}

function example(kind, t) {
  const data = {
    chat: [
      '',
      t('Name three benefits of local inference. Be concise.', 'Nenne kurz drei Vorteile lokaler Modelle.'),
      '',
    ],
    choice: [
      t('A laptop should run quietly while a game is open.', 'Ein Laptop soll beim Spielen leise bleiben.'),
      t('Which option frees up GPU memory?', 'Was gibt GPU-Speicher frei?'),
      t(
        'Start a second chat model\nPause the models\nIncrease context length',
        'Zweites Chatmodell starten\nModelle pausieren\nKontext verlängern',
      ),
    ],
    noul: [
      t('The build finished with two errors.', 'Der Build endete mit zwei Fehlern.'),
      t('Was the build successful?', 'War der Build erfolgreich?'),
      t('No\nYes', 'Nein\nJa'),
    ],
    score: [
      t('The service is down for all users.', 'Der Dienst ist für alle Nutzer ausgefallen.'),
      t('How urgent is this issue?', 'Wie dringend ist das Problem?'),
      t('Low\nMedium\nCritical', 'Gering\nMittel\nKritisch'),
    ],
  }[kind]
  return { kind, context: data[0], question: data[1], options: data[2] }
}
function result(data, trial, lang, t) {
  const number = (n, d = 0) =>
    Number(n).toLocaleString(lang, { minimumFractionDigits: d, maximumFractionDigits: d })
  const elapsed = (n) => (n < 1000 ? number(n) + ' ms' : number(n / 1000, 2) + ' s')
  if (trial.kind === 'chat')
    return {
      text: data.text,
      detail:
        t('First text after ', 'Erster Text nach ') +
        elapsed(data.ttft_ms) +
        ' · ' +
        t('Total ', 'Gesamt ') +
        elapsed(data.elapsed_ms) +
        (data.finish_reason === 'length' ? t(' · Token limit', ' · Tokenlimit') : ''),
    }
  const lines = trial.options
    .map((s, i) => [data.probabilities[i], s])
    .sort((a, b) => b[0] - a[0])
    .map(([weight, s]) => number(weight * 100, 1) + ' %   ' + s)
  if (trial.kind === 'score')
    lines.unshift('Ø ' + number(data.score, 2) + ' / ' + (trial.options.length - 1) + '\n')
  return {
    text: lines.join('\n'),
    detail:
      elapsed(data.elapsed_ms) +
      t(' total', ' gesamt') +
      (data.input_tokens ? ' · ' + data.input_tokens + t(' input tokens', ' Eingabetokens') : ''),
  }
}

export function createSpark(host) {
  const { t, snapshot, invoke, save, say, choose, go, render, inspect, fail } = host
  let device = {},
    v = SHORT,
    working = '',
    taskId = '',
    trialKey = '',
    mode = 'choice',
    screenRequest = false
  let tray = false,
    personal = {},
    forms = {},
    answers = {},
    stream = '',
    drafts = {}
  const context = () => {
    const base = snapshot(),
      r = base.report || {},
      key = v === D ? mode : 'chat',
      formKey = v + '-' + key
    return {
      ...base,
      device,
      v,
      x: drafts[v] || saved(r, v),
      pending: working,
      r,
      formKey,
      form: forms[formKey] || example(key, t),
      answer: answers[formKey],
    }
  }
  function reset() {
    drafts = {}
    forms = {}
    answers = {}
    personal = {}
    v = SHORT
    mode = 'choice'
    stream = ''
    trialKey = ''
  }
  const call = (p, action, data = {}) => invoke('spark_operation', { id: p.id, action, ...data })
  const connected = () => isSpark(snapshot().active)
  function select(id) {
    const { r } = context()
    if (!families.includes(id)) return
    v = variantFor(id, r)
    if (id === Q && personal.qwen) v = personal.qwen
  }
  function detect() {
    if (snapshot().env.os !== 'windows') return Promise.resolve()
    return invoke('device_info')
      .then((data) => {
        device = data || {}
      })
      .catch(() => {})
  }
  async function refreshTray() {
    const ctx = context(),
      { r, lib, info } = ctx
    try {
      tray = await invoke('tray_update', {
        spark: connected(),
        language: lib.language,
        tooltip: connected() ? components.tooltip(ctx) : 'Eclipse · vLLM',
        keepDisplay: r.keep_display === true,
        gaming: r.profile === 'gaming',
        monitor: lib.monitor || info.monitor || '',
      })
    } catch {
      tray = false
    }
  }
  async function renew() {
    const { active, r } = context()
    if (isSpark(active) && active.sparkMode === 'standalone') {
      const inFlight =
        r.desired === 'on' &&
        r.profile !== 'gaming' &&
        (r.active > 0 ||
          r.queued > 0 ||
          r.decision_metrics?.running > 0 ||
          r.state === 'starting' ||
          working === 'trial')
      await invoke('load_power', { active: !!inFlight, display: r.keep_display === true }).catch(() => {})
    }
  }
  async function adopt(next) {
    const prefs = await invoke('spark_preferences')
    return importBar(next, prefs, snapshot().info.list)
  }
  async function confirm(title, body, ok, danger = false) {
    const wasBar = snapshot().view === 'bar'
    if (wasBar) await go('overview')
    const answer = await choose(title, body, ok, danger)
    if (wasBar) await go('bar')
    return answer
  }
  function repaint() {
    const { view } = snapshot()
    if (connected() && ['overview', 'bar', 'models', 'trial', 'access'].includes(view)) render()
  }
  async function command(action, data = {}) {
    const { active, p } = context()
    if (!connected() || p.id !== active.id) return
    if (working && !['cancel-prepare', 'stop'].includes(action)) return
    const parent = working
    if (!parent) {
      working = action
      taskId = p.id
    }
    repaint()
    try {
      const response = await call(p, action, data)
      if (snapshot().active?.id !== p.id) return
      if (['save', 'start'].includes(action)) {
        delete drafts[data.variant]
        if (family(data.variant) === Q) personal.qwen = null
      }
      if (action === 'prepare') say(t('Ready to start.', 'Startbereit.'))
      if (action === 'save') say(t('Settings saved.', 'Einstellungen gespeichert.'))
      if (action === 'copy-key')
        say(
          t(
            'Key copied. Clear your clipboard after use.',
            'Schlüssel kopiert. Zwischenablage nach Gebrauch leeren.',
          ),
        )
      return response
    } finally {
      if (!parent) {
        working = ''
        taskId = ''
      }
      if (snapshot().active?.id === p.id) {
        if (['start', 'stop', 'gaming'].includes(action)) await host.refreshDecision()
        if (!['open-web', 'copy-key', 'trial'].includes(action)) await inspect(true)
        repaint()
      }
    }
  }
  async function launch(variant, x, kind, quick = false) {
    const { active: p, r } = context()
    if (!p || working) return
    if (!r.state || r.error) {
      await inspect(true)
      return
    }
    if (variant === D && r.variant !== D && inUse(r, D) && r.state !== 'failed') {
      return say(t('Decision is already paired.', 'Decision ist bereits parallel ausgewählt.'))
    }
    const data = { variant, ...(quick ? {} : { settings: x }) }
    if (kind === 'save') return command('save', data)
    if (r.profile === 'gaming') throw 'gaming'
    if (p.sparkMode === 'standalone' && needsFiles(r, variant, x)) {
      const question =
        t('Prepare ', 'Vorbereiten · ') +
        names[family(variant)] +
        (x.with_decision ? ' + Decision' : '') +
        '?'
      const size = { [Q]: 50, [M]: 65, [D]: 8 }[family(variant)] + (x.with_decision ? 8 : 0)
      const processor =
        family(variant) === Q
          ? t(
              '\n\nQwen requires three Python modules for text and vision. Eclipse checks their pinned SHA-256 digests before running them in the offline-mode container.',
              '\n\nQwen benötigt drei Python-Module für Text und Bilder. Eclipse prüft ihre fest hinterlegten SHA-256-Werte vor der Ausführung im Container im Offline-Modus.',
            )
          : ''
      if (
        !(await confirm(
          question,
          t('Allow about ', 'Plane etwa ') +
            size +
            t(
              ' GB for weights plus Docker images and unpacking space. Eclipse downloads pinned files from Hugging Face and Docker Hub. Their terms apply. This will not launch the model.',
              ' GB für Gewichte ein, zuzüglich Docker-Images und Platz zum Entpacken. Eclipse lädt festgelegte Versionen von Hugging Face und Docker Hub. Deren Bedingungen gelten. Der Modellstart erfolgt separat.',
            ) +
            processor,
          t('Download', 'Herunterladen'),
        ))
      )
        return
      return command('prepare', data)
    }
    const willReload = r.desired === 'on' && r.state !== 'off' && r.state !== 'failed'
    if (willReload && r.variant === variant && !changed(x, saved(r, variant), true) && !r.error) {
      if (!quick && changed(x, saved(r, variant))) return command('save', data)
      return say(t('Already selected.', 'Bereits ausgewählt.'))
    }
    if (
      willReload &&
      !(await confirm(
        t('Change the active model?', 'Aktives Modell wechseln?'),
        t(
          'Existing model processes will stop. Running or queued requests may be interrupted.',
          'Die bisherigen Modelle werden entladen. Laufende und wartende Anfragen können abbrechen.',
        ) +
          ' ' +
          summary(r, t),
        t('Switch', 'Wechseln'),
        true,
      ))
    )
      return
    return command('start', data)
  }
  function summary(r, t) {
    return (r.active ?? 0) + t(' active', ' aktiv') + ' · ' + (r.queued ?? 0) + t(' queued', ' wartend')
  }

  async function test() {
    if (working) return
    const { formKey, form, r, lib } = context()
    if (!ready(r, v)) throw 'not_ready'
    const options = form.options
      .split('\n')
      .map((s) => s.trim())
      .filter(Boolean)
    if (!form.question.trim()) throw t('Enter a question.', 'Frage eintragen.')
    if (
      v === D &&
      (options.length < 2 ||
        options.length > 256 ||
        new Set(options).size !== options.length ||
        (form.kind === 'noul' && options.length !== 2))
    )
      throw form.kind === 'noul'
        ? t('Enter two different lines.', 'Zwei unterschiedliche Zeilen eingeben.')
        : t('Enter 2 to 256 different options.', '2 bis 256 unterschiedliche Optionen eingeben.')
    const trial = { ...form, options, max_tokens: 1024 }
    trialKey = formKey
    stream = ''
    delete answers[formKey]
    try {
      const answer = await command('trial', { variant: v, trial })
      if (answer) answers[formKey] = result(answer, trial, lib.language, t)
    } finally {
      if (!answers[formKey] && stream)
        answers[formKey] = { text: stream, detail: t('Incomplete response', 'Unvollständige Antwort') }
      trialKey = ''
      stream = ''
      repaint()
    }
  }
  async function handle(action, button) {
    const id = button?.dataset.value
    const { view, r, p, lib, x, formKey, form, answer, active, decisions } = context()
    const stopClef = localClef(decisions).canStop
    if (action === 'mode' && view === 'connection' && isSpark(p)) {
      p.name = document.querySelector('[name=name]').value
      p.sparkMode = id
      p.target = ''
      return render()
    }
    if (['minimal', 'all'].includes(action) && view === 'appearance') {
      await save({
        ...lib,
        showLoad: action === 'all',
        showGpu: action === 'all',
        cards: action === 'minimal' ? (lib.cards || []).map((c) => ({ ...c, pinned: false })) : lib.cards,
        sparkBar: {
          ...lib.sparkBar,
          compact: action === 'minimal' || lib.sparkBar.compact,
          hidden: action === 'minimal' ? [...optional] : [],
        },
      })
      return render()
    }
    if (!isSpark(active) || active.id !== p?.id) return
    switch (action) {
      case 'import':
        await save(await adopt(lib))
        return say(t('Bar appearance imported.', 'Leistendesign übernommen.'))
      case 'model':
        select(id)
        return go('models')
      case 'edit':
        return go('models')
      case 'home':
        return go('overview')
      case 'access':
        return go('access')
      case 'trial':
        return go('trial')
      case 'probe':
        return inspect(true)
      case 'reset':
        drafts[v] = defaults(v)
        return render()
      case 'play': {
        if (!families.includes(id)) return
        if (id === D) return host.openDecisions(D)
        const next = variantFor(id, r)
        if (ready(r, next)) {
          v = next
          return go('trial')
        }
        const values = saved(r, next)
        if (active.sparkMode === 'standalone' && needsFiles(r, next, values)) {
          v = next
          await go('models')
          return launch(next, values, 'prepare', true)
        }
        return launch(next, values, 'start', true)
      }
      case 'start':
      case 'prepare':
      case 'save':
        if (v === D && action === 'start') return host.openDecisions(D)
        return launch(v, x, action)
      case 'stop':
        if (!r.state || r.error || (r.desired !== 'on' && !stopClef)) return
        if (
          (stopClef || r.active || r.queued || r.decision_metrics?.running || working === 'trial') &&
          !(await confirm(
            t('Stop active models?', 'Aktive Modelle stoppen?'),
            [r.desired === 'on' ? summary(r, t) : '', stopClef ? 'Clef Flash' : '']
              .filter(Boolean)
              .join(' + ') +
              '. ' +
              t('Requests may be interrupted.', 'Anfragen können abbrechen.'),
            t('Stop', 'Stopp'),
            true,
          ))
        )
          return
        return command('stop')
      case 'gaming':
        if (
          r.profile !== 'gaming' &&
          (r.desired === 'on' || stopClef) &&
          !(await confirm(
            t('Pause for gaming?', 'Für Gaming pausieren?'),
            t(
              'Unload managed N1X models. Select the connection for clients again after resuming.',
              'Verwaltete N1X-Modelle entladen. Nach der Pause die Clientverbindung erneut wählen.',
            ) +
              ' ' +
              [r.desired === 'on' ? summary(r, t) : '', stopClef ? 'Clef Flash' : '']
                .filter(Boolean)
                .join(' + '),
            t('Pause', 'Pausieren'),
          ))
        )
          return
        return command(r.profile === 'gaming' ? 'normal' : 'gaming')
      case 'display':
        return command('toggle-display')
      case 'cancel-prepare':
      case 'open-web':
        return command(action)
      case 'copy-key':
        if (
          await confirm(
            t('Copy private API key?', 'Privaten API-Schlüssel kopieren?'),
            t(
              'Other applications can read your clipboard. Clear it after use.',
              'Andere Anwendungen können deine Zwischenablage lesen. Leere sie nach Gebrauch.',
            ),
            t('Copy', 'Kopieren'),
          )
        )
          return command('copy-key')
        return
      case 'send':
        return test()
      case 'clear':
      case 'example':
        forms[formKey] =
          action === 'example'
            ? example(form.kind, t)
            : { kind: form.kind, options: '', context: '', question: '' }
        delete answers[formKey]
        return render()
      case 'copy':
      case 'copy-url':
        await navigator.clipboard.writeText(action === 'copy' ? answer.text : id)
        return say(t('Copied', 'Kopiert'))
      case 'option': {
        const [next, values] = adjust(v, x, button.dataset.field, JSON.parse(id))
        if (next !== v) delete drafts[v]
        v = next
        drafts[v] = values
        if (family(v) === Q) personal.qwen = v
        return render()
      }
      case 'trial-kind':
        mode = JSON.parse(id)
        return render()
    }
  }
  function input(field) {
    const key = field.dataset.trial
    if (key) {
      const { form, formKey } = context()
      forms[formKey] = { ...form, [key]: field.value }
    }
    if (field.dataset.pref === 'transparency')
      document.querySelector('#spPercent').textContent = field.value + t('%', ' %')
  }
  async function preference(field) {
    const { lib } = snapshot()
    const key = field.dataset.pref
    const bar = { ...lib.sparkBar }
    if (key === 'pinned') return save({ ...lib, pinned: field.checked })
    if (key === 'showGpu' || key === 'showLoad' || lib.profiles.some((p) => p.id === key)) {
      await save(toggleDisplay(lib, 'visible:' + key))
      return render()
    }
    if (optional.includes(key)) {
      const hidden = new Set(bar.hidden)
      if (field.checked) hidden.delete(key)
      else hidden.add(key)
      bar.hidden = [...hidden]
    } else if (key === 'transparency') bar.transparency = Number(field.value)
    else if (['compact', 'minimized'].includes(key)) bar[key] = field.checked
    else return
    await save({ ...lib, sparkBar: bar })
    if (optional.includes(key)) render()
  }
  async function event(payload) {
    const { lib, info, r, active } = context()
    if (document.querySelector('dialog')?.open) return
    if (payload === 'bar' && active) return go('bar')
    if (payload === 'profiles') {
      if (!active) {
        screenRequest = true
        return
      }
      if (!isSpark(active)) return go('overview')
      select(family(r.variant) || Q)
      return go('models')
    }
    if (payload === 'decisions') return host.openDecisions()
    if (payload === 'appearance' || payload === 'catalog') return go(payload)
    if (payload === 'add' && snapshot().view === 'bar') return go('welcome')
    if (
      ['compact', 'pinned', 'center'].includes(payload) ||
      payload.startsWith('fade:') ||
      payload.startsWith('visible:')
    )
      return host.displayAction(payload)
    if (payload.startsWith('screen:')) {
      const monitor = payload.slice(7)
      if (info.list.some((m) => m.key === monitor)) {
        await save({ ...lib, monitor })
        await host.place()
        render()
      }
      return
    }
    if (!isSpark(active)) return
    if (payload === 'trial') {
      v = r.variant || SHORT
      return go('trial')
    }
    if (payload.startsWith('play:')) return handle('play', { dataset: { value: payload.slice(5) } })
    if (['stop', 'display', 'gaming'].includes(payload)) return handle(payload)
  }
  async function listen() {
    if (!window.__TAURI__.event?.listen) return
    await window.__TAURI__.event.listen('eclipse-tray', ({ payload }) =>
      event(payload).catch(fail).finally(refreshTray),
    )
    await window.__TAURI__.event.listen('eclipse-delta', ({ payload }) => {
      if (!trialKey || typeof payload !== 'string') return
      stream += payload
      answers[trialKey] = { text: stream }
      const field = document.querySelector('#spOutput')
      if (field && context().formKey === trialKey) {
        field.value = stream
        field.scrollTop = field.scrollHeight
      }
    })
  }
  function show(page) {
    return components[page](context())
  }
  return {
    reset,
    select,
    refreshTray,
    renew,
    detect,
    listen,
    adopt,
    call,
    handle,
    input,
    preference,
    show,
    get device() {
      return device
    },
    get tray() {
      return tray
    },
    get pending() {
      return working
    },
    get busyId() {
      return taskId
    },
    get profilesRequested() {
      return screenRequest
    },
  }
}
