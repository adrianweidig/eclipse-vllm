import { escape as e } from './state.mjs'
import { icon } from './icons.mjs'
import {
  D,
  families,
  inUse,
  isSpark,
  label,
  meters,
  names,
  precision,
  ready,
  saved,
  size,
  variantFor,
} from './spark.mjs'
import {
  sectionName,
  decisionFields,
  records,
  decisionRow,
  hasChooser,
  localTarget,
  represented,
  hasLease,
} from './decisions.mjs'

export const cardFor = (lib, profile) =>
  lib.cards
    ?.map((c) => (c.role === 'vision' ? { ...c, role: 'decision' } : c))
    .find((c) => c.profile === profile) || {
    profile,
    role: 'auto',
    alias: '',
    model: '',
    pinned: false,
  }

export function setCard(lib, card) {
  if (!lib.profiles.some((p) => p.id === card.profile && !isSpark(p))) return lib
  if (card.decision && (card.role !== 'decision' || !card.model)) {
    card = { ...card }
    delete card.decision
  }
  const cards = (lib.cards || []).filter((c) => c.profile !== card.profile)
  if (card.role !== 'auto' || card.alias || card.model || card.pinned) cards.push(card)
  return { ...lib, cards }
}

export const roles = (t) => ({
  auto: t('Automatic', 'Automatisch'),
  chat: 'Chat',
  decision: t('Decision model', 'Entscheidungsmodell'),
  embedding: t('Embeddings', 'Einbettungen'),
  other: t('Other', 'Weitere'),
})
export const group = (role) => (role === 'vision' ? 'decision' : role)
export const groupNames = (t) => ({
  chat: 'Chat',
  decision: sectionName(t),
  embedding: t('Embeddings', 'Einbettungen'),
  other: t('Other models', 'Weitere Modelle'),
})
const glyph = { chat: 'chat', decision: 'rank', vision: 'vision', embedding: 'cube', other: 'server' }
export const roleOptions = (t) => Object.entries(roles(t))
export function inferRole(id) {
  if (!id) return 'other'
  if (['Cloudflare/clef-flash', 'vllm-sr/d3-flash'].includes(id)) return 'decision'
  if (/(?:^|[./_-])(?:embed(?:ding)?s?|bge|e5)(?:[./_-]|$)/i.test(id)) return 'embedding'
  if (/(?:^|[./_-])(?:decision|reranker|reward|ranker)(?:[./_-]|$)/i.test(id)) return 'decision'
  if (/(?:^|[./_-])(?:chat|instruct|qwen[0-9.]*|mistral|llama|gemma|gpt|deepseek)(?:[./_-]|$)/i.test(id))
    return 'chat'
  return 'other'
}
export function displayId(id) {
  if (typeof id !== 'string' || id.includes('..')) return false
  const parts = id.split('/')
  return (
    parts.length <= 2 &&
    parts.every(
      (s) =>
        s.length <= (parts.length === 1 ? 128 : 96) &&
        /^[a-z0-9][a-z0-9._-]*$/i.test(s) &&
        (parts.length === 1 || !s.endsWith('.')),
    )
  )
}
export const ids = (r) => (Array.isArray(r?.models) ? [...new Set(r.models.filter(displayId))] : [])
const shortId = (id) => id?.split('/').pop() || ''
export function describe(lib, p, r, t, decisions = null) {
  const card = cardFor(lib, p.id)
  const models = ids(r)
  const actual = models[0] || ''
  const id = card.model || actual || p.model
  const usage =
    hasLease(decisions) && decisions.active === p.id && localTarget(lib, p, card)
      ? t('Shared with clients', 'Für Clients aktiv')
      : ''
  const automatic = inferRole(id)
  const role = card.role === 'auto' ? automatic : card.role
  const live = r?.state === 'ready' && !r.error
  const confirmed = live && !!id && models.includes(id)
  const status = confirmed
    ? t('Ready', 'Bereit')
    : live && card.model
      ? t('Other ID', 'Andere ID')
      : live
        ? t('ID unknown', 'ID unklar')
        : !r
          ? t('Unchecked', 'Ungeprüft')
          : r.state === 'auth'
            ? t('Locked', 'Gesperrt')
            : r.state === 'unsupported'
              ? t('Unknown', 'Unbekannt')
              : r.container === 'running'
                ? t('Service on', 'Dienst an')
                : r.container === 'exited'
                  ? t('Stopped', 'Gestoppt')
                  : t('Offline', 'Offline')
  const name = card.alias || shortId(id) || p.name
  return {
    role,
    id,
    name,
    status,
    confirmed,
    card,
    models,
    actual,
    usage,
    automatic,
    detail: [roles(t)[role], usage, p.name, id, status].filter(Boolean).join(' · '),
  }
}

export function localState(r, v, t) {
  if (ready(r, v)) return v === D && r.variant !== D ? t('Paired', 'Parallel') : t('Running', 'Aktiv')
  if (!r || r.error || !r.state) return t('Unchecked', 'Ungeprüft')
  if (inUse(r, v)) return r.state === 'ready' ? t('Unconfirmed', 'Unbestätigt') : label(r, t)
  if (v === D && r.desired === 'on' && r.variant !== D && !r.settings?.with_decision)
    return t('Off in profile', 'Im Profil aus')
  if (r.prepared?.[v] === false) return t('Not installed', 'Fehlt lokal')
  return t('Stopped', 'Gestoppt')
}

export function visibilityItems({ t, lib, decisions, serviceReports }) {
  const active = lib.profiles.find((p) => p.id === lib.active)
  const visible = (id) => !lib.sparkBar.hidden.includes(id)
  const items = isSpark(active) ? families.filter((k) => k !== D).map((k) => [k, names[k], visible(k)]) : []
  if (hasChooser(lib)) items.push(['decisions', sectionName(t), visible('decisions')])
  for (const p of lib.profiles.filter((p) => !isSpark(p) && p.id !== lib.active)) {
    const c = describe(lib, p, serviceReports?.get(p.id), t, decisions)
    if (represented(lib, p, c.card)) continue
    items.push([p.id, c.name, c.card.pinned])
  }
  if (isSpark(active)) {
    const labels = ['VRAM', t('Shared', 'Geteilt'), 'RAM']
    items.push(...meters.map((k, n) => [k, labels[n], visible(k)]))
  } else
    items.push(
      ['showLoad', t('Requests', 'Anfragen'), lib.showLoad],
      ['showGpu', t('GPU usage', 'GPU-Last'), lib.showGpu],
    )
  return items
}

export function displaySections(ctx, check) {
  const { lib, t, serviceReports } = ctx
  const groups = { ...groupNames(t), metrics: t('Metrics', 'Messwerte') }
  const items = visibilityItems(ctx)
  const keyOf = (k) => {
    if (k === 'decisions') return 'decision'
    if (families.includes(k)) return 'chat'
    const p = lib.profiles.find((p) => p.id === k)
    if (!p) return 'metrics'
    return group(describe(lib, p, serviceReports.get(p.id), t, ctx.decisions).role)
  }
  return Object.entries(groups)
    .map(([k, name]) => {
      const options = items.filter(([id]) => keyOf(id) === k)
      return options.length
        ? `<div class="visibilityGroup" role="group" aria-labelledby="visibility-${k}"><strong id="visibility-${k}">` +
            e(name) +
            '</strong><div>' +
            options
              .map(([id, label, on]) =>
                check(id, id === 'decisions' ? t('Model selector', 'Modellauswahl') : label, on),
              )
              .join('') +
            '</div></div>'
        : ''
    })
    .join('')
}

export function menuOptions(ctx) {
  const { lib, info, report } = ctx
  return {
    german: lib.language === 'de',
    spark: isSpark(lib.profiles.find((p) => p.id === lib.active)),
    transparency: lib.sparkBar.transparency,
    compact: lib.sparkBar.compact,
    pinned: lib.pinned,
    monitor: lib.monitor || info.monitor || '',
    gaming: report?.profile === 'gaming',
    keepDisplay: report?.keep_display === true,
    items: visibilityItems(ctx),
  }
}
export function toggleDisplay(lib, action) {
  if (action === 'pinned') return { ...lib, pinned: !lib.pinned }
  if (action === 'center') return { ...lib, position: 0.5 }
  if (action === 'compact') return { ...lib, sparkBar: { ...lib.sparkBar, compact: !lib.sparkBar.compact } }
  if (/^fade:\d{1,2}$/.test(action) && Number(action.slice(5)) <= 75)
    return { ...lib, sparkBar: { ...lib.sparkBar, transparency: Number(action.slice(5)) } }
  if (!action.startsWith('visible:')) return lib
  const key = action.slice(8)
  if (key === 'showLoad' || key === 'showGpu') return { ...lib, [key]: !lib[key] }
  if ([...families, ...meters, 'decisions'].includes(key)) {
    const hidden = new Set(lib.sparkBar.hidden)
    if (hidden.has(key)) hidden.delete(key)
    else hidden.add(key)
    return { ...lib, sparkBar: { ...lib.sparkBar, hidden: [...hidden] } }
  }
  const card = cardFor(lib, key)
  return setCard(lib, { ...card, pinned: !card.pinned })
}

export const pinnedOthers = (lib) =>
  lib.profiles.filter((p) => p.id !== lib.active && !isSpark(p) && cardFor(lib, p.id).pinned)
export function pinLayout(lib) {
  const items = pinnedOthers(lib).filter((p) => !represented(lib, p, cardFor(lib, p.id)))
  const limit = isSpark(lib.profiles.find((p) => p.id === lib.active)) ? 2 : 3
  const more = Math.max(0, items.length - limit)
  const shown = items.slice(0, limit)
  return { shown, more, width: shown.length * (lib.sparkBar.compact ? 116 : 139) + (more ? 47 : 0) }
}
export function pinSlots({ lib, serviceReports, t, decisions }) {
  const { shown, more } = pinLayout(lib)
  const slots = shown.map((p) => {
    const c = describe(lib, p, serviceReports.get(p.id), t, decisions)
    return {
      role: group(c.role),
      html: `<button class="linkedSlot ${c.confirmed ? 'confirmed' : ''}" title="${e(c.detail)}" data-act="use-profile" data-value="${e(p.id)}"><strong>${e(c.name)}</strong><small>${icon(glyph[c.role], 12)}${e(c.status)}</small></button>`,
    }
  })
  if (more)
    slots.push({
      role: 'other',
      html: `<button class="extraModels" data-act="catalog" title="${t('All models', 'Alle Modelle')}">+${more}</button>`,
    })
  return slots
}
export function rail(slots, t) {
  return Object.entries(groupNames(t))
    .map(([k, title]) => {
      const items = slots.filter((s) => s.role === k)
      return items.length
        ? `<div role="group" aria-label="${e(title)}" class="roleRail ${k}"><span class="railKey" title="${e(title)}">${icon(glyph[k], 15)}<span>${e(k === 'decision' ? 'Decision' : title)}</span></span>${items.map((s) => s.html).join('')}</div>`
        : ''
    })
    .join('')
}

export function catalog(ctx) {
  const { lib, report, serviceReports, t, decisions, button } = ctx
  const entries = []
  const row = ({ role, name, detail, status, on, action, value, hideKey, visible }) => {
    const pin = visible ? t('Hide from bar', 'Aus Leiste entfernen') : t('Show on bar', 'Auf Leiste anzeigen')
    const open = t('Settings', 'Einstellungen') + ' · ' + name
    entries.push({
      kind: group(role),
      on,
      html: `<div class="catalogRow ${on ? 'verified' : ''}">
      <button class="catalogOpen" data-act="${action}" data-value="${e(value)}" title="${e(open)}">
      <span class="roleIcon">${icon(glyph[role], 19)}</span><span><strong>${e(name)}</strong><small>${e(detail)}</small></span></button>
      <span class="catalogState">${e(status)}</span>
      <button data-act="toggle-card" data-value="${e(hideKey)}" class="mini flat pinCard" title="${e(pin)}" aria-label="${e(pin + ' · ' + name)}" aria-pressed="${visible}">${icon('pin')}</button>
      <button data-act="${action}" data-value="${e(value)}" aria-label="${e(open)}" title="${e(open)}" class="mini flat">${icon('tune')}</button>
    </div>`,
    })
  }
  const spark = lib.profiles.find(isSpark)
  const visible = (k) => !lib.sparkBar.hidden.includes(k)
  if (spark) {
    const r = spark.id === lib.active ? report : serviceReports.get(spark.id)
    for (const key of families.filter((key) => key !== D)) {
      const v = variantFor(key, r)
      const details = r && !r.error ? [precision(v), size(saved(r, v).context_window || 8192)] : []
      row({
        role: 'chat',
        name: names[key],
        detail: [spark.name, ...details].filter(Boolean).join(' · '),
        status: localState(r, v, t),
        on: !!ready(r, v),
        action: 'catalog-spark',
        value: key,
        hideKey: key,
        visible: visible(key),
      })
    }
  }
  const managed = records(ctx)
  for (const item of managed) entries.push({ kind: 'decision', on: item.ready, html: decisionRow(item, ctx) })
  for (const p of lib.profiles.filter((p) => !isSpark(p))) {
    if (represented(lib, p, cardFor(lib, p.id))) continue
    const c = describe(lib, p, p.id === lib.active ? report : serviceReports.get(p.id), t, decisions)
    row({
      role: c.role,
      name: c.name,
      detail: [roles(t)[c.role], c.usage, p.name, c.id].filter(Boolean).join(' · '),
      status: c.status,
      on: c.confirmed,
      action: 'edit-card',
      value: p.id,
      hideKey: p.id,
      visible: c.card.pinned,
    })
  }
  const groups = Object.entries(groupNames(t))
    .map(([key, title]) => {
      const list = entries.filter((x) => x.kind === key)
      return list.length
        ? `<section class="catalogGroup ${key}"><h4>${e(title)} <span>${list.filter((x) => x.on).length} / ${list.length} ${t('ready', 'bereit')}</span></h4>${list.map((x) => x.html).join('')}</section>`
        : ''
    })
    .join('')
  return `<div class="spread"><h2>${t('Models', 'Modelle')}</h2><div class="actions">${button('catalog-check', t('Check all', 'Alle prüfen'), 'refresh', 'small', ctx.readingFleet ? 'disabled' : '')}${button('add', t('Connect model', 'Modell anbinden'), 'plus', 'primary small')}</div></div>
    <p class="subtitle">${t('Group models by use. Pinned connections are checked while the bar is visible. Check all contacts every saved host.', 'Ordne Modelle nach Aufgabe. Die sichtbare Leiste prüft angeheftete Verbindungen. „Alle prüfen“ fragt jeden gespeicherten Host ab.')}</p>
    <div class="catalog">${groups}</div>
    <footer>${button('appearance', t('Customize bar', 'Leiste anpassen'), 'tune', 'flat')}${button('bar', t('Show bar', 'Leiste anzeigen'), 'bar', 'primary')}</footer>`
}
export function editCard(ctx, p, selectedId) {
  const { t, lib, report, serviceReports, button, field, select } = ctx
  const c = describe(lib, p, p.id === lib.active ? report : serviceReports.get(p.id), t, ctx.decisions)
  const choices = [...new Set([c.card.model, selectedId, ...c.models, p.model].filter(displayId))]
  const roleChoices = roleOptions(t)
  roleChoices[0][1] +=
    ' · ' + roles(t)[selectedId && selectedId !== c.id ? inferRole(selectedId) : c.automatic]
  return `<div class="spread"><h2>${t('Model display', 'Modellanzeige')}</h2>${button('catalog', t('All models', 'Alle Modelle'), 'back', 'flat small')}</div>
    <p class="subtitle">${e([p.name, c.usage, c.status].filter(Boolean).join(' · '))}</p>
    <form class="fields editCard" id="cardForm" data-id="${e(p.id)}" data-default-id="${e(c.actual || p.model)}" data-profile="${e(p.name)}">
      ${select('model', t('Model to track', 'Beobachtetes Modell'), selectedId ?? c.card.model, [['', t('Follow the first reported ID', 'Erster gemeldeter ID folgen')], ...choices.map((id) => [id, id]), [':manual', t('Enter a model ID…', 'Modell-ID eingeben …')]])}
      <label hidden><span>${t('Exact model ID', 'Genaue Modell-ID')}</span><input disabled name="customId" maxlength="193" placeholder="lab/vision-v2" required autocomplete="off"></label>
      <div class="pair">${select('role', t('Role', 'Aufgabe'), c.card.role, roleChoices)}${field('alias', t('Bar label', 'Name in der Leiste'), c.card.alias, 'maxlength="36" placeholder="' + e(shortId(c.id) || p.name) + '"')}</div>
      ${decisionFields(ctx, c.card, p)}
      <label class="spCheck" ${localTarget(lib, p, c.card) ? 'hidden' : ''}><input name="pinned" type="checkbox" ${c.card.pinned ? 'checked' : ''}>${t('Pin to the bar across profiles', 'Profilübergreifend an die Leiste heften')}</label>
      <p class="cardHint" ${localTarget(lib, p, c.card) ? 'hidden' : ''}>${t('The active connection remains visible. Pinning checks the service every 30 seconds while the bar is visible. The role and label affect Eclipse only.', 'Die aktive Verbindung bleibt sichtbar. Angeheftete Dienste werden bei sichtbarer Leiste alle 30 Sekunden geprüft. Aufgabe und Name gelten nur für Eclipse.')}</p>
      <div class="note decisionHint" ${c.card.role === 'decision' ? '' : 'hidden'}>${icon('info')}<span>${t('A fixed ID must match the service. In Decision models, choose Use or Start to share it with clients.', 'Die feste ID muss mit dem Dienst übereinstimmen. Unter „Entscheidungsmodelle“ gibst du das Modell mit „Nutzen“ oder „Starten“ für Clients frei.')}</span></div>
      <footer>${button('use-profile', t('Open profile', 'Profil öffnen'), 'server', 'flat', 'data-value="' + e(p.id) + '"')}<button type="submit" class="primary">${icon('check')}${t('Save display', 'Anzeige speichern')}</button></footer>
    </form>`
}
