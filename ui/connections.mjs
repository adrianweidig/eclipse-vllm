import { escape as e } from './state.mjs'
import { icon } from './icons.mjs'

const origin = (p) => {
  try {
    return new URL(p.url).origin
  } catch {
    return ''
  }
}
export function connectionKey(p) {
  if (p.kind === 'spark') return 'spark'
  if (p.kind === 'endpoint') return 'endpoint:' + origin(p)
  return [p.kind, (p.target || '').toLowerCase(), p.port].join(':')
}
// Only append proposals. Never replace settings or adopt unattended changes.
export function mergeConnections(lib, proposals) {
  if (!Array.isArray(proposals) || !proposals.length || proposals.length > 8) throw 'discovery_invalid'
  const ids = new Set(lib.profiles.map((p) => p.id))
  const keys = new Set(lib.profiles.map(connectionKey))
  const additions = []
  let skipped = 0
  for (const p of proposals) {
    const key = connectionKey(p)
    if (keys.has(key)) {
      skipped++
      continue
    }
    if (!p.id || ids.has(p.id)) throw 'discovery_invalid'
    additions.push(p)
    ids.add(p.id)
    keys.add(key)
  }
  if (additions.length + lib.profiles.length > 32) throw 'discovery_limit'
  return {
    skipped,
    additions,
    library: {
      ...lib,
      active: lib.active || additions[0]?.id || '',
      profiles: [...lib.profiles, ...additions],
    },
  }
}

function route(p, t) {
  const host = p.controller || p.kind
  const names = { linux: 'Linux', ssh: 'SSH', wsl: 'WSL 2', spark: 'RTX Spark N1X' }
  if (p.kind === 'spark')
    return p.sparkMode === 'supervisor'
      ? 'RTX Spark N1X · ' + t('existing controller', 'vorhandene Steuerung')
      : 'RTX Spark N1X · WSL 2 · ' + p.target
  const hostInfo = [names[host], p.target].filter(Boolean).join(' · ')
  if (p.kind !== 'endpoint')
    return hostInfo + ' · ' + t('Port ', 'Port ') + p.port + (p.model ? ' · ' + p.model : '')
  return [p.url, hostInfo, p.service ? p.serviceType + ' · ' + p.service : t('API only', 'Nur API')]
    .filter(Boolean)
    .join('  /  ')
}
export function discoveryView(ctx) {
  const { t, lib, flow, assistant, login, button, notice } = ctx
  const cli = assistant === 'claude' ? 'Claude Code' : 'Codex'
  const locked = !!flow.id || !!flow.starting
  const pending = !!flow.id && !flow.result
  const docs = assistant === 'claude' ? 'code.claude.com/docs/en/setup' : 'developers.openai.com/codex/cli'
  const info = login?.signedIn
    ? t('CLI signed in', 'CLI angemeldet')
    : login?.installed === false
      ? t('Install CLI · ', 'CLI installieren · ') + docs
      : login
        ? t('Sign in to the CLI', 'CLI-Anmeldung erforderlich')
        : t('Checking the local CLI…', 'Lokale CLI wird geprüft…')
  const goBack = button('discover-back', t('Back', 'Zurück'), 'back', 'flat')
  let result = '',
    apply = ''
  if (flow.result) {
    const { skipped, additions } = mergeConnections(lib, flow.result)
    result = `<div class="discoveryResults">
        ${additions.map((p) => `<div class="connectionResult">${icon(p.kind === 'endpoint' ? 'globe' : 'server', 20)}<span><strong>${e(p.name)}</strong><small>${e(route(p, t))}</small></span></div>`).join('')}
        ${skipped ? notice(t('Already saved, unchanged', 'Bereits gespeichert, unverändert') + ' · ' + skipped) : ''}
        </div>`
    if (additions.length)
      apply = button(
        'accept-connections',
        t('Add', 'Hinzufügen') + ' · ' + additions.length,
        'plus',
        'primary',
      )
  }
  return `<main class="discoverPage">
    <div class="discoverHeader"><span class="badgeIcon">${icon('spark', 24)}</span><div><span class="eyebrow">ECLIPSE · ${t('ASSISTED SETUP', 'KI-EINRICHTUNG')}</span>
    <h2>${flow.result ? t('Review connections', 'Verbindungen prüfen') : t('What would you like to connect?', 'Was möchtest du verbinden?')}</h2></div></div>
    ${
      locked
        ? `<div class="agentBadge">${icon('terminal')} ${cli}<span>${flow.result ? t('Proposal received', 'Vorschlag erhalten') : t('Interactive setup', 'Interaktive Einrichtung')}</span></div>`
        : `<div class="tabs">${button('codex', 'Codex', 'terminal', assistant === 'codex' ? 'active' : '')}${button('claude', 'Claude Code', 'terminal', assistant === 'claude' ? 'active' : '')}</div>
    <div class="spread account"><strong>${e(info)}</strong><div class="actions">${button('checkCli', t('Check CLI', 'CLI prüfen'), 'refresh', 'small')}${button('login', t('Sign in', 'Anmelden'), 'key', 'small', login?.installed ? '' : 'disabled')}</div></div>
    <label class="goalField">${t('Describe your setup or ask in the terminal', 'Beschreibe dein Vorhaben oder frage im Terminal')}
    <textarea id="connection-request" maxlength="500" rows="3" placeholder="${t('For example, connect my DGX Spark and the running vLLM service via SSH.', 'Zum Beispiel meinen DGX Spark und den laufenden vLLM-Dienst über SSH einbinden.')}">${e(flow.description)}</textarea></label>
    <p>${t('The assistant identifies the connection type, host and service. You can add multiple profiles at once.', 'Der Assistent ermittelt Verbindungstyp, Rechner und Dienst. Du kannst mehrere Profile auf einmal hinzufügen.')}</p>`
    }
    ${pending ? `<div class="connectionWait" role="status">${icon('refresh', 22)}<div><strong>${t('Continue in the terminal', 'Im Terminal fortfahren')}</strong><p>${t('Eclipse will show the proposed connections here when the assistant writes the result.', 'Sobald der Assistent sein Ergebnis speichert, erscheinen die vorgeschlagenen Verbindungen hier.')}</p></div></div>` : ''}
    ${result}
    ${flow.error ? `<p class="sysError" role="alert">${e(flow.error)}</p>` : ''}
    ${flow.result ? notice(t('Check the host and service names. Adding profiles never starts models. Eclipse checks the first connection if no profile is active.', 'Prüfe Rechner und Dienste. Das Hinzufügen startet keine Modelle. Ohne aktives Profil prüft Eclipse anschließend die erste Verbindung.'), 'lock') : notice(t('Your description and approved host details may be sent to the CLI provider. Leave out passwords and API keys. Review actions in the terminal.', 'Deine Beschreibung und freigegebene Rechnerdaten können an den CLI-Anbieter gehen. Lass Passwörter und API-Schlüssel weg. Bestätige Aktionen im Terminal.'), 'lock')}
    <footer>${flow.id ? button('cancel-connections', t('Discard', 'Verwerfen'), 'close', 'flat') : goBack}
    <div class="actions">${flow.id ? (pending ? button('read-connections', t('Check now', 'Jetzt prüfen'), 'refresh', 'small') : apply) : button('begin-connections', cli + ' · ' + t('Open terminal', 'Terminal öffnen'), 'spark', 'primary', login?.signedIn && !flow.starting ? '' : 'disabled')}</div></footer>
  </main>`
}
