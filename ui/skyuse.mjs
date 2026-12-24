import { escape as e } from './state.mjs'
import { icon } from './icons.mjs'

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

const short = (s, t) => {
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
  ['SkyUse', s?.decision ? model(s.decision, t) : null, source(s, t), service(s?.decision, t)]
    .filter(Boolean)
    .join(' · ')
export function skyChip(s, t) {
  if (!s) return ''
  const id = s.decision?.model
  const tag = id === 'Cloudflare/clef-flash' ? 'Clef' : id === 'vllm-sr/d3-flash' ? 'D3' : ''
  const state = short(s, t)
  const verified = s.enabled && s.decision?.service === 'ready'
  return `<button type="button" class="skyChip ${verified ? 'confirmed' : ''}" data-act="skyuse" title="${e(skyTitle(s, t))}" aria-label="${e(skyTitle(s, t))}">
  <strong><b></b>SkyUse</strong><small>${e(tag && state.length < 10 ? tag + ' · ' + state : state)}</small></button>`
}
export function skyCard(s, t) {
  if (!s) return ''
  const id = s.decision ? model(s.decision, t) : 'SkyUse'
  return `<button class="skyCard" data-act="skyuse" title="${e(skyTitle(s, t))}"><span class="skyGlyph">${icon('vision', 21)}</span>
    <span><strong>SkyUse · ${t('Visual decisions', 'Bildentscheidungen')}</strong><small>${e(s.decision ? id + ' · ' + protocol(s.decision) : source(s, t))}</small></span>
    <span class="skyTag ${s.enabled && s.decision?.service === 'ready' ? 'confirmed' : ''}">${e(short(s, t))}</span>${icon('next')}</button>`
}
export function skyView(s, t, button) {
  const header = `<div class="spread"><h2>SkyUse</h2>${button('sky-refresh', t('Refresh', 'Aktualisieren'), 'refresh', 'small')}</div>`
  if (!s?.decision)
    return (
      header +
      `<p class="subtitle">${t('The local configuration cannot be confirmed. No previous status is shown.', 'Die lokale Konfiguration lässt sich gerade nicht bestätigen. Frühere Statuswerte werden ausgeblendet.')}</p>`
    )
  const role = s.decision
  const live = role.service === 'ready'
  const schedule = s.schedule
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
    <div class="spHero"><div class="spread"><span class="eyebrow">${t('VISUAL DECISION', 'BILDENTSCHEIDUNG')}</span><span class="skyTag ${live && s.enabled ? 'confirmed' : ''}">${e(short(s, t))}</span></div>
    <h2>${e(model(role, t))}</h2><div class="spHeroStats">${e(source(s, t))} · ${protocol(role)}</div></div>
    <div class="sysGrid">
      ${field(t('Service', 'Dienst'), service(role, t))}
      ${field(t('Model serving', 'Ladezustand'), live ? t('Ready per API', 'Laut API bereit') : t('Unconfirmed', 'Unbestätigt'))}
      ${field(t('SkyUse mode', 'SkyUse-Modus'), !s.enabled ? t('Events', 'Ereignisse') : s.onDemand ? t('On demand', 'Auf Abruf') : t('Configured', 'Konfiguriert'))}
    </div>
    ${s.onDemand ? `<p>${t('SkyUse can release this model between sessions. A configured profile does not confirm cached weights or a running request.', 'SkyUse kann das Modell zwischen Sitzungen entladen. Aus dem Profil allein lässt sich weder der lokale Gewichtsbestand noch eine laufende Anfrage ablesen.')}</p>` : ''}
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
    <p>${t('NVIDIA Decision ranks text separately. Stopping Eclipse models leaves SkyUse running.', 'NVIDIA Decision bewertet Text separat. „Modelle stoppen“ lässt SkyUse unberührt.')}</p>
  </section>`
  )
}
