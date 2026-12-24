import { escape as e } from './state.mjs'
import { icon } from './icons.mjs'

// This is an assignment, not a second model or a readiness signal.
export const skyMotion = (s, profile) =>
  s?.motionUsesDecision === true && profile?.kind === 'spark' && profile.sparkMode === 'supervisor'
export const sharedVision = (s) =>
  s?.motionOnVision === true &&
  s.enabled === true &&
  s.source !== 'external' &&
  s.decision?.protocol === 'systemone'
export const skyTasks = (s, t) => (sharedVision(s) ? t('Vision + text', 'Bild + Text') : t('Vision', 'Bild'))
export const motionUse = (s, p, card, t) =>
  p?.kind === 'endpoint' && card.model && s?.motionProfiles?.includes(p.id)
    ? sharedVision(s)
      ? t('SkyUse (vision + text)', 'SkyUse (Bild + Text)')
      : t('SkyUse motion', 'SkyUse (Bewegung)')
    : ''

// An edited card may keep its UUID. Drop stale associations immediately,
// including when a response was already in flight at the time of the edit.
export function currentLinks(s, previous, current) {
  if (!s?.motionProfiles?.length || previous === current) return s
  const endpoint = (lib, id) => lib.profiles.find((p) => p.id === id && p.kind === 'endpoint')?.url
  const selection = (lib, id) => lib.cards?.find((c) => c.profile === id)?.model
  const motionProfiles = s.motionProfiles.filter(
    (id) =>
      endpoint(current, id) &&
      endpoint(current, id) === endpoint(previous, id) &&
      selection(current, id) &&
      selection(current, id) === selection(previous, id),
  )
  return { ...s, motionProfiles }
}

export const decisionUse = (s, profile, t) =>
  skyMotion(s, profile)
    ? t('Text ranking · SkyUse motion', 'Textauswahl · SkyUse (Bewegung)')
    : t('Text ranking', 'Textauswahl')

const source = (s, t) =>
  ({
    managed: t('Managed locally · on demand', 'Lokal verwaltet · auf Abruf'),
    custom: t('Custom local endpoint', 'Eigener lokaler Endpunkt'),
    local: t('Local endpoint', 'Lokaler Endpunkt'),
    external: t('External endpoint', 'Externer Endpunkt'),
  })[s?.source] || t('Configuration unavailable', 'Konfiguration unklar')

const service = (r, t) =>
  ({
    ready: t('Model ID verified', 'Modell-ID bestätigt'),
    auth: t('Authorization required', 'Anmeldung erforderlich'),
    timeout: t('No response in time', 'Keine rechtzeitige Antwort'),
    unreachable: t('Unreachable', 'Nicht erreichbar'),
    different: t('Different model reported', 'Andere Modell-ID gemeldet'),
    unconfirmed: t('Service not confirmed', 'Dienst unbestätigt'),
    external: t('Not probed', 'Nicht abgefragt'),
  })[r?.service] || t('Unknown', 'Unbekannt')

export const skyState = (s, t) => {
  if (s?.enabled === false) return t('Events only', 'Nur Ereignisse')
  if (s?.decision?.service === 'ready') return t('Ready', 'Bereit')
  if (s?.source === 'external') return t('External', 'Extern')
  if (s?.decision?.service === 'different') return t('Other ID', 'Andere ID')
  if (s?.decision?.service === 'auth') return t('Locked', 'Gesperrt')
  if (s?.onDemand) return t('On demand', 'Auf Abruf')
  return t('Unconfirmed', 'Unbestätigt')
}
const model = (r, t) => r?.model || t('Custom model', 'Eigenes Modell')
const protocol = (r) =>
  r?.protocol === 'systemone' ? 'vLLM System One' : r?.protocol === 'openai' ? 'OpenAI API' : '—'
export const skyTitle = (s, t) =>
  ['SkyUse', s?.decision ? model(s.decision, t) : null, skyTasks(s, t), source(s, t), service(s?.decision, t)]
    .filter(Boolean)
    .join(' · ')
export const skySummary = (s, t) =>
  [
    skyTasks(s, t),
    'SkyUse',
    s.decision?.model,
    s.source === 'external' ? t('External', 'Extern') : s.decision ? protocol(s.decision) : source(s, t),
  ]
    .filter(Boolean)
    .join(' · ')
export function skyName(s, t) {
  const id = s?.decision?.model
  return (
    { 'Cloudflare/clef-flash': 'Clef Flash', 'vllm-sr/d3-flash': 'D3 Flash' }[id] ||
    id?.split('/').pop() ||
    t('Vision model', 'Bildmodell')
  )
}
export function skyChip(s, t) {
  if (!s) return ''
  const verified = s.enabled && s.decision?.service === 'ready'
  return `<button type="button" class="skyChip linkedSlot ${verified ? 'confirmed' : ''}" data-act="skyuse" title="${e(skyTitle(s, t))}" aria-label="${e(skyTitle(s, t))}">
  <strong>${e(skyName(s, t))}</strong><small>${icon('vision', 12)}${e(skyState(s, t))}</small></button>`
}
export function skyCard(s, t) {
  if (!s) return ''
  const info = [skyTasks(s, t), 'SkyUse', s.decision ? protocol(s.decision) : source(s, t)].join(' · ')
  return `<button class="skyCard" data-act="skyuse" title="${e(skyTitle(s, t))}"><span class="skyGlyph">${icon('vision', 20)}</span>
    <span><strong>${e(skyName(s, t))}</strong><small>${e(info)}</small></span>
    <span class="skyTag ${s.enabled && s.decision?.service === 'ready' ? 'confirmed' : ''}">${e(skyState(s, t))}</span>${icon('next')}</button>`
}
export function skyView(s, t, button) {
  const header = `<div class="spread"><h2>Decision · ${e(skyName(s, t))}</h2>${button('sky-refresh', t('Refresh', 'Aktualisieren'), 'refresh', 'small')}</div>`
  if (!s?.decision)
    return (
      header +
      `<p class="subtitle">${t('The local configuration cannot be confirmed. No previous status is shown.', 'Die lokale Konfiguration lässt sich gerade nicht bestätigen. Frühere Statuswerte werden ausgeblendet.')}</p>`
    )
  const role = s.decision
  const live = role.service === 'ready'
  const schedule = s.schedule
  const usageNote = [
    sharedVision(s)
      ? t(
          'Images and text describing motion share one service.',
          'Bilder und Bewegungsdaten in Textform sind demselben Dienst zugeordnet.',
        )
      : '',
    s.onDemand
      ? t(
          'SkyUse can unload the model between sessions.',
          'SkyUse kann das Modell zwischen Sitzungen entladen.',
        )
      : '',
  ]
    .filter(Boolean)
    .join(' ')
  const extra = [
    ['grounding', t('Grounding', 'Bildlokalisierung')],
    ['planner', t('Planner', 'Planung')],
  ].filter(([k]) => s[k])
  const field = (k, v) => `<div><small>${e(k)}</small><strong>${e(v)}</strong></div>`
  const privacy =
    s.source === 'external'
      ? t(
          'Eclipse never contacts external SkyUse endpoints. Readiness and load state are unknown.',
          'Eclipse fragt externe SkyUse-Endpunkte nicht ab. Bereitschaft und Ladezustand bleiben unbekannt.',
        )
      : t(
          'Local model list only. No sessions, images, credentials or model starts.',
          'Nur lokale Modelllisten. Keine Sitzungen, Bilder, Schlüssel oder Modellstarts.',
        )
  return (
    header +
    `<section class="skyDetail">
    <div class="spHero"><div class="spread"><span class="eyebrow">SKYUSE  /  ${e(skyTasks(s, t).toUpperCase())}</span><span class="skyTag ${live && s.enabled ? 'confirmed' : ''}">${e(skyState(s, t))}</span></div>
    <h2>${e(model(role, t))}</h2><div class="spHeroStats">${e(source(s, t))} · ${protocol(role)}</div></div>
    <div class="sysGrid">
      ${field(t('Service', 'Dienst'), service(role, t))}
      ${field(t('Model serving', 'Ladezustand'), live ? t('Ready per API', 'Laut API bereit') : t('Unconfirmed', 'Unbestätigt'))}
      ${field(t('SkyUse mode', 'SkyUse-Modus'), !s.enabled ? t('Events', 'Ereignisse') : s.onDemand ? t('On demand', 'Auf Abruf') : t('Configured', 'Konfiguriert'))}
    </div>
    ${usageNote ? `<p>${e(usageNote)}</p>` : ''}
    <h4>${t('Live defaults', 'Vorgaben für Livebilder')}</h4>
    <div class="sysGrid">
    ${field(t('Parallel · limit', 'Parallel · Limit'), schedule.parallel + ' / ' + schedule.limit)}
    ${field(t('Start interval', 'Startabstand'), schedule.stagger + ' ms')}
    ${field(t('Latency target', 'Latenzziel'), schedule.target == null ? '—' : schedule.target + ' ms')}
    </div>
    <div class="roleList">
    ${(s.otherProfiles || []).map((id) => `<div><span>${t('Other profile', 'Weiteres Profil')}</span><strong>${e(id)}</strong><small>${t('Configured only', 'Nur konfiguriert')}</small></div>`).join('')}
    ${extra.map(([key, title]) => `<div><span>${title}</span><strong>${e(model(s[key], t))}</strong><small>${service(s[key], t)}</small></div>`).join('')}
    </div>
    <p class="note">${icon('lock')}${e(privacy)}</p>
    <div class="spread"><p>${t('SkyUse manages this connection independently.', 'SkyUse verwaltet diese Verbindung separat.')}</p>${button('catalog', t('All models', 'Alle Modelle'), 'back', 'flat small')}</div>
  </section>`
  )
}
