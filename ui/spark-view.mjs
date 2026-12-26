import { escape as e, asPercent } from './state.mjs'
import { icon as icon } from './icons.mjs'
import { localState, pinSlots, rail, visibilityItems, displaySections } from './model-cards.mjs'
import {
  decisionChip,
  decisionGroup,
  describeActive,
  localClef,
  records,
  sectionName,
  visibleChooser,
} from './decisions.mjs'
import {
  Q,
  M,
  D,
  LONG,
  SHORT,
  windows,
  variantFor,
  families,
  family,
  names,
  size,
  saved,
  ready,
  inUse,
  meters,
  memory,
  estimate,
  gib,
  precision,
  label,
  needsFiles,
  sequences,
  changed,
} from './spark.mjs'

const disabled = (condition) => (condition ? 'disabled' : '')
const chosen = (value) => (value ? 'selected' : '')
const keyNames = (t) => ({
  ...names,
  vram: 'VRAM',
  shared: t('Shared', 'Geteilt'),
  ram: 'RAM',
})
const fmt = (n, lib, d = 1) =>
  Number.isFinite(n)
    ? n.toLocaleString(lib.language, { minimumFractionDigits: d, maximumFractionDigits: d })
    : '—'
export const ctl = (action, text, ico = '', style = '', off = false, value = '') =>
  `<button type="button" class="${style}" data-act="sp-${action}" data-value="${e(value)}" ${disabled(off)}>${ico ? icon(ico) : ''}${e(text)}</button>`
const tiny = (action, title, ico, off = false, style = '', value = '') =>
  `<button type="button" class="mini ${style}" data-act="${action}" data-value="${e(value)}" title="${e(title)}" aria-label="${e(title)}" ${disabled(off)}>${icon(ico)}</button>`
const inputs = (
  label,
  items,
  key,
  active,
  act = 'option',
) => `<div class="spLine"><span>${e(label)}</span><div class="spSwitch" role="group" aria-label="${e(label)}">
  ${items.map(([value, caption]) => `<button type="button" data-act="sp-${act}" data-field="${key}" data-value="${e(JSON.stringify(value))}" aria-pressed="${value === active}">${e(caption)}</button>`).join('')}</div></div>`

export function connect({ env, device, p, lib, detected, t, field, datalist, formFooter, notice }) {
  const integrated = p.sparkMode === 'supervisor'
  const fresh = !lib.profiles.some((x) => x.id === p.id)
  const target = (
    mode,
    title,
    desc,
    off = false,
  ) => `<button class="spTarget" data-act="sp-mode" data-value="${mode}" type="button" aria-pressed="${p.sparkMode === mode}" ${disabled(off)}>
    ${icon(mode === 'supervisor' ? 'chip' : 'terminal', 22)}<span><strong>${title}</strong><small>${desc}</small></span>${icon(p.sparkMode === mode ? 'check' : 'next')}</button>`
  return `<div class="spHead"><div><span class="eyebrow">WINDOWS &nbsp; / &nbsp; ARM64</span><h2>RTX Spark N1X</h2></div>
    <span class="pill ${device.n1x ? 'good' : ''}"><b></b>${device.n1x ? t('N1X detected', 'N1X erkannt') : t('Check device', 'Gerät prüfen')}</span></div>
    <p class="subtitle">${t(
      'Manage chat and decision models. Saving a profile never loads a model.',
      'Chat- und Entscheidungsmodelle steuern. Beim Speichern wird kein Modell geladen.',
    )}</p>
    <form id="settings" class="fields spConnection">
    ${field('name', t('Profile name', 'Profilname'), p.name, 'required maxlength="64"')}
    <div class="spTargets">
    ${target(
      'supervisor',
      t('Use existing controller', 'Vorhandene Steuerung nutzen'),
      env.sparkInstalled
        ? t(
            'Local supervisor detected. Keep your models, clients and settings.',
            'Lokaler Supervisor erkannt. Modelle, Clients und Einstellungen bleiben erhalten.',
          )
        : t('No compatible Windows supervisor detected.', 'Kein kompatibler Windows-Supervisor erkannt.'),
      !env.sparkInstalled,
    )}
    ${target(
      'standalone',
      t('Set up in WSL 2', 'In WSL 2 einrichten'),
      t(
        'Use local Docker and NVIDIA GPU access. Prepare each model on demand.',
        'Lokales Docker und NVIDIA-GPU nutzen. Modelle einzeln bei Bedarf laden.',
      ),
    )}</div>
    ${
      integrated
        ? fresh
          ? `<label class="spCheck"><input id="spImport" type="checkbox" checked>${t('Import screen, position and bar appearance once', 'Bildschirm, Position und Leistendesign einmalig übernehmen')}</label>`
          : ctl('import', t('Reimport bar appearance', 'Leistendesign erneut übernehmen'), 'refresh', 'small')
        : `<div class="spDistro">${field('target', t('WSL distribution', 'WSL-Distribution'), p.target, 'list="targets" required maxlength="96" placeholder="Ubuntu-24.04"')}
       <button type="button" data-act="detect">${icon('refresh')}${t('Detect', 'Erkennen')}</button></div>${datalist('targets', detected.distros)}`
    }
    </form>
    ${notice(
      integrated
        ? t(
            'The bar reads live settings locally. API keys stay with the supervisor.',
            'Die Leiste liest den aktuellen Zustand lokal. API-Schlüssel bleiben beim Supervisor.',
          )
        : t(
            'Use a regular WSL user with Python 3 and local Docker. Reserve 8000 for chat, 8002 for NVIDIA and 8101 for Clef.',
            'WSL-Benutzer ohne Root-Rechte, Python 3 und lokales Docker erforderlich. Ports 8000 für Chat, 8002 für NVIDIA und 8101 für Clef freihalten.',
          ),
      'lock',
    )}
    ${formFooter(p)}`
}

function numbers(ctx) {
  const { lib, r, device, t } = ctx,
    data = memory(r, device)
  return meters.map((key, n) => {
    const [used, total] = data[key]
    const amount = fmt(used / gib, lib)
    const limit = fmt(total / gib, lib)
    return {
      key,
      title: keyNames(t)[key],
      amount,
      limit,
      ratio: total > 0 && Number.isFinite(used) ? Math.min(1, used / total) : 0,
      n,
    }
  })
}
export function gauges(ctx) {
  return numbers(ctx)
    .map(
      ({ key, title, amount, limit, ratio }) =>
        `<div class="spMeter ${key}"><div><strong>${title}</strong><span>${amount} / ${limit} GiB</span></div><progress max="1" value="${ratio}" aria-label="${title}"></progress></div>`,
    )
    .join('')
}
function overall(ctx) {
  const { r } = ctx,
    c = localClef(ctx.decisions)
  if (r?.desired === 'on' || r?.profile === 'gaming' || r?.error || r?.state === 'failed') return r
  if (c.loading) return { ...r, ready: false, state: 'starting' }
  return c.ready && c.owned ? { ...r, state: 'ready', ready: true } : r
}
function stopDisabled(ctx) {
  const { r, pending, decisions } = ctx
  return (
    !r ||
    !!r.error ||
    (r.desired !== 'on' && !localClef(decisions).canStop) ||
    pending === 'stop' ||
    decisions?.busy
  )
}
export function tooltip(ctx) {
  const { r, t } = ctx
  return [
    'Eclipse · ' +
      (r?.desired === 'on'
        ? (names[family(r.variant)] || 'vLLM') +
          (r.decision_ready && r.variant !== D ? ' + Decision' : '') +
          ' · '
        : '') +
      label(overall(ctx), t),
    numbers(ctx)
      .map((m) => m.title + ' ' + m.amount + ' GiB')
      .join(' · '),
    ...(visibleChooser(ctx.lib) ? [describeActive(ctx).detail] : []),
  ].join('\n')
}
const condition = (r, t) =>
  `<span class="spState ${r?.ready ? 'ok' : r?.error || r?.state === 'failed' ? 'bad' : ''}"><b></b>${e(label(r, t))}</span>`
export function strip(ctx) {
  const { t, lib, r, pending, mark } = ctx
  const b = lib.sparkBar,
    visible = (key) => !b.hidden.includes(key)
  const data = numbers(ctx)
  return `<div class="spStrip ${b.compact ? 'dense' : 'wide'}">
    <div class="grip" data-drag title="${t('Drag to another display', 'Auf einen anderen Bildschirm ziehen')}">${mark}<div><strong>Eclipse</strong>${condition(overall(ctx), t)}</div></div>
    ${rail(
      [
        ...families
          .filter((id) => id !== D && visible(id))
          .map((id) => {
            const v = variantFor(id, r),
              on = ready(r, v),
              opt = saved(r, v)
            const state = localState(r, v, t)
            const details = precision(v) + ' · ' + size(opt.context_window || 8192)
            const title = [names[id], state, t('Settings', 'Einstellungen')].join(' · ')
            const play = on ? t('Quick test', 'Kurztest') : t('Start', 'Start')
            const starting = !on && inUse(r, v) && r.state === 'starting'
            const failed = !on && inUse(r, v) && r.state === 'failed'
            return {
              role: 'chat',
              html: `<div class="spSlot c${families.indexOf(id)} ${on ? 'isOn' : failed ? 'failed' : ''}">
          <button data-act="sp-model" data-value="${id}" title="${e(title)}" aria-label="${e(title)}">
            <strong>${names[id]}</strong><small>${e(starting || failed ? state : details)}</small></button>
          ${tiny('sp-play', play + ' · ' + names[id], on ? 'terminal' : 'play', !!pending || starting || (!on && r?.profile === 'gaming'), 'spRun', id)}
        </div>`,
            }
          }),
        ...(visibleChooser(lib) ? [{ role: 'decision', html: decisionChip(ctx) }] : []),
        ...pinSlots(ctx),
      ],
      t,
    )}
    <div class="spBarActions">
    ${tiny('sp-stop', t('Stop N1X models', 'N1X-Modelle stoppen'), 'stop', stopDisabled(ctx), 'danger')}
    ${tiny('overview', t('Models', 'Modelle'), 'dash')}
    ${lib.profiles.length > 1 ? tiny('cycle', t('Next profile', 'Nächstes Profil'), 'next') : ''}</div>
    ${data
      .filter((m) => visible(m.key))
      .map(
        (m) =>
          `<div class="spSmall ${m.key}" title="${m.title} · ${m.amount} / ${m.limit} GiB"><span>${m.title}</span><strong>${m.amount} <small>GiB</small></strong><progress value="${m.ratio}" max="1"></progress></div>`,
      )
      .join('')}
    <div class="spBarActions">${tiny('appearance', t('Customize bar', 'Leiste anpassen'), 'tune')}${tiny('minimize', t('Hide', 'Ausblenden'), 'minus')}</div>
    </div>`
}

export function appearance(ctx) {
  const available = visibilityItems(ctx)
  const { t, lib, info, select, button } = ctx,
    b = lib.sparkBar
  const screens = info.list.map((m, n) => [
    m.key,
    `${t('Screen', 'Bildschirm')} ${m.number || n + 1} · ${m.width} × ${m.height} · ${m.scale}${t('%', ' %')}`,
  ])
  const preview = available
    .filter(([, , on]) => on)
    .map(([id, name]) => {
      const label = id === 'decisions' ? describeActive(ctx).label : name
      return `<span title="${e(label)}">${e(label)}</span>`
    })
    .join('')
  const check = (key, title, on) =>
    `<label class="spCheck"><input type="checkbox" data-pref="${e(key)}" ${on ? 'checked' : ''}><span>${e(title)}</span></label>`
  return `<h2>${t('Control bar', 'Modellleiste')}</h2><p class="subtitle">${t(
    'Drag the logo to move the bar. Right-click for display options. Hiding an item leaves the service running.',
    'Am Logo verschieben, per Rechtsklick anpassen. Ausgeblendete Modelle laufen weiter.',
  )}</p>
  <div class="spPreview" role="group" aria-label="${t('Bar preview', 'Leistenvorschau')}"><div class="grip">${ctx.mark}<strong>Eclipse</strong></div>
  ${preview}${icon('tune')}</div>
  <form id="appearance" class="fields spForm">${select('monitor', t('Screen', 'Bildschirm'), lib.monitor, [['', t('Primary display', 'Hauptbildschirm')], ...screens])}
    <div class="spRow">${check('pinned', t('Always on top', 'Im Vordergrund'), lib.pinned)}${check('compact', t('Compact', 'Kompakt'), b.compact)}${check('minimized', t('Hide at login', 'Bei Anmeldung ausblenden'), b.minimized)}</div>
    <label class="spRange"><span>${t('Transparency', 'Transparenz')}</span>
      <small aria-hidden="true">0–75${t('%', ' %')}</small>
      <input id="spTransparency" type="range" min="0" max="75" step="1" data-pref="transparency" value="${b.transparency}">
      <output for="spTransparency" id="spPercent">${b.transparency}${t('%', ' %')}</output></label>
    <div class="spread"><strong>${t('Visible items', 'Sichtbare Elemente')}</strong><div class="actions">${ctl('minimal', 'Minimal', '', 'small flat')}${ctl('all', t('Show all', 'Alle anzeigen'), '', 'small flat')}</div></div>
    <div class="visibilityGroups">${displaySections(ctx, check)}</div>
    ${lib.profiles.some((p) => p.kind !== 'spark' && p.id !== lib.active) ? `<small>${t('Pinned connections are checked every 30 seconds while the bar is visible.', 'Angeheftete Verbindungen werden bei sichtbarer Leiste alle 30 Sekunden geprüft.')}</small>` : ''}
  </form>
  <footer>${button('catalog', t('Manage models', 'Modelle verwalten'), 'cube', 'flat')}${button('center', t('Center', 'Zentrieren'), 'desktop', 'flat')}${button('bar', t('Show bar', 'Leiste anzeigen'), 'bar', 'primary')}</footer>`
}

function download({ r, t, lib, pending }) {
  if (!r?.preparing && pending !== 'prepare') return ''
  const d = r?.preparing || {},
    title = names[family(d.model)] || 'vLLM'
  const stage = d.stage === 'image' ? t('Container image', 'Container-Image') : t('Weights', 'Gewichte')
  return `<div class="spDownload"><div><strong>${title} · ${stage}</strong><span>${d.total_bytes ? fmt(d.downloaded_bytes / gib, lib) + ' / ' + fmt(d.total_bytes / gib, lib) + ' GiB' : t('Preparing…', 'Vorbereitung …')}</span>
  <progress ${d.total_bytes ? `value="${Number(d.downloaded_bytes) || 0}" max="${Number(d.total_bytes)}"` : ''}></progress></div>
  ${ctl('cancel-prepare', t('Cancel', 'Abbrechen'), 'close', 'small', !r?.preparing)}</div>`
}
function modelButton(ctx, id) {
  const { t, r, pending, p } = ctx,
    v = variantFor(id, r),
    values = saved(r, v)
  const on = ready(r, v),
    loading = inUse(r, v) && !on && r.state !== 'failed'
  const prepare = p.sparkMode === 'standalone' && needsFiles(r, v, values)
  const title = on
    ? t('Quick test', 'Kurztest')
    : loading
      ? t('Loading', 'Lädt')
      : prepare
        ? t('Prepare', 'Vorbereiten')
        : t('Start', 'Start')
  const description = [
    precision(v),
    size(values.context_window || 8192),
    values.ssd_offload ? 'SSD' : 'GPU',
    ...(id === Q || values.vision ? ['Vision'] : []),
  ].join(' · ')
  return `<div class="spCard c${families.indexOf(id)} ${on ? 'isOn' : ''}">
    <button class="spCardName" data-act="sp-model" data-value="${id}">
     <span class="spSigil">${icon(['cube', 'spark', 'tune'][families.indexOf(id)], 21)}</span>
     <span><strong>${names[id]}</strong><small>${description}</small></span></button>
    <span class="spLive ${on ? '' : 'off'}">${e(localState(r, v, t))}</span>
    ${ctl('play', title, on ? 'terminal' : prepare ? 'hide' : 'play', 'small spPlay', !!pending || loading || !r || !!r.error || (!on && r.profile === 'gaming'), id)}
    ${tiny('sp-model', t('Settings', 'Einstellungen') + ' · ' + names[id], 'tune', false, 'flat', id)}
    </div>`
}
export function dashboard(ctx) {
  const { t, r, pending, device, lib, explain } = ctx
  const on = r.desired === 'on',
    clef = localClef(ctx.decisions),
    gaming = r.profile === 'gaming',
    gpu = device.gpu_live || {}
  const active = names[family(r.variant)] || 'vLLM',
    paired = r.decision_ready && r.variant !== D
  const phase =
    r.phase_seconds && !r.ready && !r.waiting_for_vision && on
      ? ' · ' + Math.floor(r.phase_seconds) + ' s'
      : ''
  const title = gaming
    ? t('Gaming pause', 'Gaming-Pause')
    : on
      ? active + (paired ? ' + NVIDIA Decision' : clef.ready && clef.owned ? ' + Clef Flash' : '')
      : clef.canStop
        ? 'Clef Flash'
        : t('Local models', 'Lokale Modelle')
  const headline = device.installed_bytes
    ? fmt(device.installed_bytes / gib, lib, 0) + ' GiB'
    : t('Unified memory', 'Gemeinsamer Speicher')
  const telemetry = [
    gpu.load != null ? 'GPU ' + gpu.load + '%' : null,
    gpu.temperature != null ? gpu.temperature + ' °C' : null,
    gpu.sm_mhz ? gpu.sm_mhz + ' MHz' : null,
    gpu.pstate != null ? 'P' + gpu.pstate : null,
    r.cache_usage != null ? 'KV ' + asPercent(r.cache_usage * 100) : null,
  ].filter(Boolean)
  if (r.waiting_for_vision)
    telemetry.splice(
      0,
      telemetry.length,
      t(
        'Waiting for the local vision service to release GPU memory.',
        'Wartet, bis der lokale Bilddienst GPU-Speicher freigibt.',
      ),
    )
  const error = r.error || (r.docker === false ? 'docker' : r.state === 'failed' ? 'spark_start' : null)
  return `<section class="spDash">
    <div class="spHero">
      <div class="spHead"><span class="eyebrow">RTX SPARK N1X &nbsp; / &nbsp; ${headline}</span>${condition(overall(ctx), t)}</div>
      <h2>${title}</h2>
      <div class="spHeroStats">${e(telemetry.join('  ·  ') || t('Windows · Local vLLM', 'Windows · Lokales vLLM'))}${phase}</div>
    </div>
    <div class="spGauges" title="${t('Shared graphics memory is part of system memory.', 'Geteilter Grafikspeicher ist Teil des Arbeitsspeichers.')}">${gauges(ctx)}</div>
    ${error ? `<div class="spWarning">${r.clean_exit ? t('The container exited normally. Start it again when ready.', 'Der Container wurde regulär beendet. Du kannst ihn wieder starten.') : e(explain(error))}${r.state === 'failed' && !r.error && r.desired === 'on' ? ctl('play', t('Retry start', 'Erneut starten'), 'play', 'small', !!pending, family(r.variant)) : ctl('probe', t('Refresh', 'Erneut prüfen'), 'refresh', 'small')}</div>` : ''}
    ${download(ctx)}
    <div class="spHead"><h4>Chat</h4><span class="spQueue">${e(r.active ?? '—')} ${t('active', 'aktiv')} &nbsp; · &nbsp; ${e(r.queued ?? '—')} ${t('queued', 'wartend')}${tiny('discover', t('Refresh', 'Aktualisieren'), 'refresh', false, 'flat')}</span></div>
    <div class="spList">${[Q, M].map((id) => modelButton(ctx, id)).join('')}</div>
    ${decisionGroup(ctx, 2)}
    <div class="spFoot">
      ${ctl('access', t('API access', 'API-Zugang'), 'key', 'small')}
      ${ctl('display', t('Display', 'Display') + ' ' + (r.keep_display ? t('on', 'an') : t('auto', 'auto')), 'desktop', 'small ' + (r.keep_display ? 'enabled' : ''), !!error || !!pending)}
      ${ctl('gaming', gaming ? t('Resume', 'Fortsetzen') : 'Gaming', 'power', 'small ' + (gaming ? 'enabled' : ''), !!error || !!pending)}
      ${ctl('stop', t('Stop N1X models', 'N1X-Modelle stoppen'), 'stop', 'small danger', stopDisabled(ctx))}
    </div>
  </section>`
}
const tabs = ({ t, v, r }) => {
  const tab = (id) =>
    `<button data-act="sp-model" data-value="${id}" aria-pressed="${family(v) === id}" class="c${families.indexOf(id)}"><b class="${ready(r, variantFor(id, r)) ? 'isOn' : ''}"></b>${e(names[id])}</button>`
  return `<div class="modelTabs">
    <div role="group" aria-label="Chat"><span>Chat</span>${tab(Q)}${tab(M)}</div>
    <div role="group" aria-label="${sectionName(t)}"><button data-act="decisions" aria-pressed="${v === D}">${icon('rank', 16)}${sectionName(t)}</button></div>
  </div>`
}
function fields(ctx) {
  const { t, v, x } = ctx
  const row = (key, name, values) => inputs(name, values, key, x[key])
  const toggle = [
    [false, t('Off', 'Aus')],
    [true, t('On', 'An')],
  ]
  const effort = {
    auto: 'Auto',
    none: t('Off', 'Aus'),
    low: t('Low', 'Niedrig'),
    high: t('High', 'Hoch'),
    xhigh: t('Very high', 'Sehr hoch'),
    max: 'Max',
  }
  const common = [
    row(
      'context_window',
      t('Context', 'Kontext'),
      windows.map((n) => [n, size(n)]),
    ),
    row(
      'reasoning_effort',
      t('Reasoning', 'Denkaufwand'),
      (v === M ? ['low', 'high', 'max'] : ['auto', 'none', 'low', 'high', 'xhigh']).map((id) => [
        id,
        effort[id],
      ]),
    ),
    row('ssd_offload', t('SSD offload', 'SSD-Offload'), [
      [false, t('Off · GPU', 'Aus · GPU')],
      [true, t('On · SSD', 'An · SSD')],
    ]),
    row(
      'max_num_seqs',
      t('Parallel requests', 'Parallelität'),
      (v === M ? [0, 1, 2, 4, 8] : [1, 4, 8, 16]).map((n) => [n, n || 'Auto']),
    ),
    v === M
      ? row('acceleration', t('Decoding', 'Dekodierung'), [
          ['mtp3', 'MTP 3'],
          ['eager', 'Eager'],
        ])
      : row(
          'mtp',
          t('Draft tokens', 'Token-Vorhersage'),
          (v === LONG ? [0, 1] : [0, 1, 2, 3]).map((n) => [n, n || t('Off', 'Aus')]),
        ),
    ...(v === M ? [row('vision', 'Vision', toggle)] : []),
    row('with_decision', t('Pair NVIDIA with chat', 'NVIDIA parallel zum Chat'), toggle),
  ]
  return `<div class="spLines">${common.join('')}</div>`
}
export function editor(ctx) {
  const { t, r, v, x, p, lib, pending, device } = ctx
  const source = saved(r, v),
    dirty = changed(x, source),
    restart = changed(x, source, true)
  const live = inUse(r, v) && r.state !== 'failed'
  const prepared = p.sparkMode === 'supervisor' || !needsFiles(r, v, x)
  const disabled = !r.state || !!r.error || !!pending || r.docker === false
  const disabledSave = disabled || !dirty || (live && restart)
  const dedicated = memory(r, device).vram[1] / gib || 72
  const { budget, kv, shared } = estimate(v, x, dedicated)
  const title = names[family(v)]
  const specs =
    v === D
      ? 'NVFP4 · 8K · GPU'
      : precision(v) +
        ' · ' +
        size(x.context_window) +
        ' · ' +
        sequences(v, x) +
        ' ' +
        t('parallel', 'parallel')
  const startLabel = !prepared
    ? t('Prepare', 'Vorbereiten')
    : live
      ? restart
        ? t('Reload', 'Neu laden')
        : t('Selected', 'Ausgewählt')
      : t('Start', 'Start')
  const kvLabel =
    v === D
      ? t('2–256 options', '2–256 Optionen')
      : 'KV / ' + size(x.context_window) + ' ≈ ' + fmt(kv, lib) + ' GiB'
  const sharedLabel =
    shared > 0
      ? t('incl. ~', 'davon ca. ') + fmt(shared, lib) + ' GiB ' + t('shared', 'geteilt')
      : t('Within GPU budget', 'Im GPU-Budget')
  return `<section class="spEditor">${tabs(ctx)}<div class="spHead"><div><h2>${title}</h2><p>${specs}</p></div>
  ${ctl('trial', t('Quick test', 'Kurztest'), 'terminal', 'small')}</div>
  ${
    v === D
      ? `<div class="spDecision"><strong>${t('Rank, classify or score', 'Auswählen, zuordnen oder bewerten')}</strong>
  <p>${t('Test 2 to 256 options with up to 8,192 input tokens. Use Decision models to manage the service and its client connection.', 'Teste zwei bis 256 Optionen mit bis zu 8.192 Eingabetokens. Unter „Entscheidungsmodelle“ steuerst du den Dienst und die Clientverbindung.')}</p>
  ${ctl('trial', t('Try Decision', 'Decision ausprobieren'), 'spark', 'primary')}</div>`
      : fields(ctx)
  }
  <div class="spEstimate"><div><small>${t('Estimated VRAM', 'VRAM-Schätzung')}</small><strong>≈ ${fmt(budget, lib)} GiB</strong></div>
    <div><span>${kvLabel}</span><span>${sharedLabel}</span></div>
    <div><span>${x.with_decision ? t('With NVIDIA Decision', 'Mit NVIDIA Decision') : v === D ? t('GPU only', 'Nur GPU') : t('Includes cache', 'Inkl. Cache')}</span>
      <span>${v === D ? 'NVFP4' : x.ssd_offload ? t('Embeddings on SSD', 'Embeddings auf SSD') : t('Embeddings on GPU', 'Embeddings auf GPU')}</span></div></div>
  ${download(ctx)}
  <footer>
    <div class="actions">${v !== D ? ctl('reset', t('Defaults', 'Standard'), 'refresh', 'small flat') : ''}${condition(r, t)}</div>
    <div class="actions">${v !== D ? ctl('save', t('Save', 'Speichern'), 'check', '', disabledSave) : ''}
    ${v === D && prepared ? ctx.button('decisions', sectionName(t), 'rank', 'primary') : ctl(prepared ? 'start' : 'prepare', startLabel, prepared ? 'play' : 'hide', 'primary', disabled || (!prepared && r.preparing) || (prepared && (r.profile === 'gaming' || (live && !restart))))}</div>
  </footer></section>`
}

export function trialView(ctx) {
  const { t, v, r, form, answer, pending } = ctx
  const decision = v === D
  const optionsLabel = {
    choice: t('One option per line', 'Eine Option pro Zeile'),
    noul: t('No first, then yes', 'Oben Nein, darunter Ja'),
    score: t('Scale from low to high', 'Skala von niedrig bis hoch'),
  }[form.kind]
  const writing = pending === 'trial'
  const field = (id, title, rows = 2) =>
    `<label><span>${title}</span><textarea rows="${rows}" maxlength="65536" spellcheck="false" data-trial="${id}" ${disabled(writing)}>${e(form[id])}</textarea></label>`
  const output = `<label class="spOutput"><span>${decision ? t('Relative weights', 'Relative Gewichte') : t('Answer', 'Antwort')}</span>
  <textarea readonly id="spOutput" rows="${decision ? 6 : 9}">${e(answer?.text || '')}</textarea></label>`
  const available = ready(r, v)
  return `<section class="spTrial">
  <div class="spHead"><div><span class="eyebrow">${t('LOCAL TEST', 'LOKALER TEST')}</span><h2>${names[family(v)]}</h2></div>
  ${ctl('edit', t('Settings', 'Einstellungen'), 'tune', 'small')}</div>
  ${
    decision
      ? inputs(
          t('Task', 'Aufgabe'),
          [
            ['choice', t('Choose', 'Auswahl')],
            ['noul', t('Yes / no', 'Ja / Nein')],
            ['score', t('Score', 'Skala')],
          ],
          'kind',
          form.kind,
          'trial-kind',
        )
      : ''
  }
  <div class="spHead"><small>${decision ? t('2–256 options · 8,192 tokens total', '2–256 Optionen · 8.192 Tokens insgesamt') : t('Single request · No saved history', 'Einzelanfrage · Kein gespeicherter Verlauf')}</small>
   <div class="actions">${ctl('example', t('Example', 'Beispiel'), '', 'small flat', writing)}${ctl('clear', t('Clear', 'Leeren'), '', 'small flat', writing)}</div></div>
  ${decision ? field('context', t('Context', 'Kontext')) : ''}
  ${field('question', t('Question', 'Frage'), decision ? 2 : 4)}
  ${decision ? `<div class="spTwo">${field('options', optionsLabel, 6)}${output}</div>` : output}
  <div class="spResult" aria-live="polite">${e(
    writing
      ? t('Waiting for response…', 'Warte auf Antwort …')
      : answer?.detail ||
          (available
            ? t('Ready', 'Bereit')
            : localState(r, v, t) +
              ' · ' +
              t('Start this model to run a test.', 'Modell für einen Test starten.')),
  )}</div>
  <footer>
    ${ctl('copy', t('Copy result', 'Ergebnis kopieren'), 'copy', 'flat', !answer?.text || writing)}
    ${
      available
        ? ctl(
            'send',
            decision ? t('Evaluate', 'Bewerten') : t('Send', 'Senden'),
            'play',
            'primary',
            !!pending,
          )
        : ctl(
            'play',
            t('Start profile', 'Profil starten'),
            'play',
            'primary',
            !!pending || r.profile === 'gaming',
            family(v),
          )
    }
  </footer></section>`
}

export function access(ctx) {
  const { t, r, p } = ctx
  const endpoints = [
    ['Chat · OpenAI API', 'http://127.0.0.1:8000/v1', r.chat_ready],
    ...records(ctx)
      .filter((m) => m.active)
      .map((m) => [m.name, m.origin + '/v1/' + m.protocol, m.ready]),
  ]
  return `<section class="spAccess"><div class="spHead"><h2>${t('Local API access', 'Lokaler API-Zugang')}</h2>${condition(overall(ctx), t)}</div>
 <p>${t(
   'The chat service and NVIDIA use the N1X key. Decision clients follow the active model and its own access settings.',
   'Chat und NVIDIA verwenden den N1X-Schlüssel. Entscheidungsclients nutzen das aktive Modell mit dessen Zugangseinstellungen.',
 )}</p>
 ${endpoints
   .map(
     ([
       name,
       url,
       live,
     ]) => `<div class="spEndpoint"><div><strong>${e(name)}</strong> · ${live ? t('Ready', 'Bereit') : t('Offline', 'Offline')}<code>${e(url)}</code></div>
 ${tiny('sp-copy-url', t('Copy address', 'Adresse kopieren'), 'copy', false, '', url)}</div>`,
   )
   .join('')}
 ${ctx.button('decisions', sectionName(t), 'rank', 'small')}
 ${p.sparkMode === 'supervisor' ? ctl('open-web', t('Open web chat', 'Webchat öffnen'), 'globe', '', !r.chat_ready) : ''}
 ${ctl('copy-key', t('Copy API key', 'API-Schlüssel kopieren'), 'key', 'primary', !r.chat_ready && !r.decision_ready)}
 <p>${t(
   'Copying replaces your clipboard. Clear it after use. Eclipse keeps no key in its Windows profile.',
   'Kopieren überschreibt die Zwischenablage. Leere sie nach Gebrauch. Eclipse speichert keinen Schlüssel im Windows-Profil.',
 )}</p>
 <footer>${ctl('home', t('Back to models', 'Zurück zu Modellen'), 'back', 'flat')}</footer></section>`
}
