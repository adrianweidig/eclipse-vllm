import { escape as e } from './state.mjs'
import { icon } from './icons.mjs'

export function updateError(code, t) {
  return (
    {
      update_signature: t(
        'Signature check failed. The package was rejected.',
        'Signaturprüfung fehlgeschlagen. Paket abgelehnt.',
      ),
      update_manifest: t(
        'Invalid release information. No changes were made.',
        'Ungültige Versionsdaten. Es wurde nichts installiert.',
      ),
      update_store: t(
        'Check the local update folder and available space.',
        'Lokalen Updateordner und freien Speicher prüfen.',
      ),
      update_busy: t('An update task is already running.', 'Eine Updateprüfung läuft bereits.'),
      update_install: t(
        'Installation did not complete. You can try again.',
        'Installation nicht abgeschlossen. Ein neuer Versuch ist möglich.',
      ),
      update_missing: t(
        'No verified package available. Check again.',
        'Kein geprüftes Paket vorhanden. Erneut prüfen.',
      ),
      update_platform: t(
        'Use an official installer for this platform.',
        'Offiziellen Installer für diese Plattform verwenden.',
      ),
    }[code] ||
    t(
      'Could not reach the release server. Try again later.',
      'Versionsserver nicht erreichbar. Später erneut versuchen.',
    )
  )
}
function channels({ t, env, updates, skyuse, channel, button }) {
  if (!skyuse) return ''
  const item = (id, name, version, available) =>
    button(
      'select-updater',
      `${name} · v${version}`,
      '',
      'small' + (available ? ' newRelease' : ''),
      `data-value="${id}" aria-pressed="${channel === id}"`,
    )
  return `<div class="updateChannels" role="group" aria-label="${t('Update settings for', 'Update-Einstellungen für')}">
    ${item('eclipse', 'Eclipse', env.version, updates.available || updates.staged)}
    ${item('skyuse', 'SkyUse', skyuse.current, skyuse.available)}
  </div>`
}

function clientMessage(code, t) {
  switch (code) {
    case 'network':
      return t(
        'GitHub is unavailable. Try again later.',
        'GitHub ist nicht erreichbar. Später erneut versuchen.',
      )
    case 'verify':
      return t('SkyUse could not verify the package.', 'SkyUse konnte das Paket nicht verifizieren.')
    case 'tool':
      return t('Check GitHub CLI and PowerShell 7.', 'GitHub CLI und PowerShell 7 prüfen.')
    case 'busy':
      return t('An update task is already running.', 'Eine Aktualisierung läuft bereits.')
    case 'deferred':
      return t('Waiting for active sessions to finish.', 'Wartet auf das Ende aktiver Sitzungen.')
    case 'restart':
      return t(
        'The installed version changed. Check again.',
        'Die installierte Version hat sich geändert. Erneut prüfen.',
      )
    case 'install':
      return t(
        'SkyUse could not complete the installation.',
        'SkyUse konnte die Installation nicht abschließen.',
      )
    default:
      return t('SkyUse could not finish this action.', 'SkyUse konnte die Aktion nicht abschließen.')
  }
}

function clientView({ t, skyuse: s, button, notice }, nav) {
  const disabled = s.working || s.busy ? 'disabled' : ''
  const header = `<div class="spread"><h2>Updates</h2>${s.managed ? button('companion-check', t('Check SkyUse', 'SkyUse prüfen'), 'refresh', 'small', disabled) : ''}</div>${nav}`
  if (!s.managed)
    return `<section class="updatesPage withChannels">${header}
    ${notice(
      t(
        'Use the official SkyUse installer to update this installation. Eclipse could not verify its managed files.',
        'Für diese Installation den offiziellen SkyUse-Installer verwenden. Eclipse konnte die verwalteten Dateien nicht bestätigen.',
      ),
    )}</section>`
  const status =
    s.working === 'apply'
      ? t('Updating SkyUse…', 'SkyUse wird aktualisiert…')
      : s.working || s.busy
        ? t('Checking SkyUse…', 'SkyUse wird geprüft…')
        : s.error
          ? t('Action incomplete', 'Aktion nicht abgeschlossen')
          : s.status === 'installed'
            ? t('Update installed', 'Update installiert')
            : s.available
              ? t('Update available', 'Update verfügbar')
              : s.status === 'current'
                ? t('Up to date', 'Auf dem neuesten Stand')
                : s.status === 'ahead'
                  ? t('Newer than stable', 'Neuer als die stabile Version')
                  : t('Installed', 'Installiert')
  const last = s.checkedAt
    ? new Date(s.checkedAt * 1000).toLocaleString(t('en-US', 'de-DE'), {
        dateStyle: 'medium',
        timeStyle: 'short',
      })
    : ''
  const waiting = s.blocked || s.status === 'deferred'
  const note = s.error
    ? clientMessage(s.error, t)
    : waiting
      ? t('Installation waits until SkyUse is idle.', 'Die Installation wartet, bis SkyUse frei ist.')
      : t(
          'SkyUse verifies its own releases and installs only between sessions. Existing clients can keep running until they reconnect.',
          'SkyUse prüft seine eigenen Pakete und installiert nur zwischen Sitzungen. Offene Clients können bis zur nächsten Verbindung weiterlaufen.',
        )
  return `<section class="updatesPage withChannels">${header}
    <div class="spHero"><span class="eyebrow">SKYUSE · v${e(s.current)}</span><h2 role="status">${e(status)}</h2>
      <div class="spHeroStats">${last ? e(t('Last checked', 'Zuletzt geprüft') + ' · ' + last) : t('Managed Windows installation', 'Verwaltete Windows-Installation')}</div>
    </div>
    ${
      s.available
        ? `<div class="spread packageRow"><span>${t('Stable release', 'Stabile Version')} · v${e(s.latest)}</span>
      ${button('companion-apply', t('Update SkyUse', 'SkyUse aktualisieren'), 'download', 'primary small', s.blocked ? 'disabled' : disabled)}</div>`
        : ''
    }
    <div class="clientPolicy"><div><strong>${t('Automatic SkyUse updates', 'Automatische SkyUse-Updates')}</strong>
    <p>${t(
      'SkyUse and Eclipse use this setting together. Eclipse checks about every 15 minutes, even in the tray. Its own update setting is separate.',
      'Diese Einstellung gilt auch für SkyUse selbst. Eclipse prüft etwa alle 15 Minuten, auch im Infobereich. Die Eclipse-Updates bleiben davon unabhängig.',
    )}</p></div>
    ${button(
      s.auto ? 'companion-disable' : 'companion-enable',
      s.auto ? t('On', 'Ein') : t('Off', 'Aus'),
      s.auto ? 'check' : '',
      'small',
      `role="switch" aria-label="${t('Automatic SkyUse updates', 'Automatische SkyUse-Updates')}" aria-checked="${Boolean(s.auto)}" ${disabled}`,
    )}</div>
    ${s.error ? `<p class="sysError" role="alert">${e(note)}</p>` : notice(note, 'lock')}
  </section>`
}

export function updateView(options) {
  const { t, env, updates: u, button, notice, skyuse } = options
  const nav = channels(options)
  if (skyuse && options.channel === 'skyuse') return clientView(options, nav)
  const staged = u.staged,
    version = staged || u.available
  const auto = u.mode === 'automatic'
  const state = u.working
    ? t('Checking packages…', 'Pakete werden geprüft…')
    : u.error
      ? t('Update unavailable', 'Update nicht möglich')
      : u.attempted
        ? t('Installation pending', 'Installation ausstehend')
        : staged
          ? t('Ready to install', 'Bereit zur Installation')
          : version
            ? t('Update available', 'Update verfügbar')
            : !u.supported
              ? t('Local build', 'Lokaler Build')
              : u.checked
                ? t('Up to date', 'Auf dem neuesten Stand')
                : t('Stable releases', 'Stabile Versionen')
  const rows = [
    [
      'automatic',
      t('Automatic', 'Automatisch'),
      u.approval
        ? t(
            'Download in the background. Authorize the package installation here.',
            'Im Hintergrund laden. Die Paketinstallation hier bestätigen.',
          )
        : t(
            'Download in the background and install on the next launch of Eclipse.',
            'Im Hintergrund laden und beim nächsten Start von Eclipse installieren.',
          ),
    ],
    [
      'notify',
      t('Notify me', 'Benachrichtigen'),
      t(
        'Check for new versions. You choose when to download.',
        'Neue Versionen suchen. Du entscheidest, wann du sie lädst.',
      ),
    ],
    [
      'manual',
      t('Manual', 'Manuell'),
      t(
        'Only contact GitHub when you choose to check.',
        'GitHub nur bei einer manuellen Prüfung kontaktieren.',
      ),
    ],
  ]
  const off = u.working || !u.supported ? 'disabled' : ''
  return `<section class="updatesPage${nav ? ' withChannels' : ''}"><div class="spread"><h2>Updates</h2>${button('update-check', nav ? t('Check Eclipse', 'Eclipse prüfen') : t('Check now', 'Jetzt prüfen'), 'refresh', 'small', off)}</div>${nav}
  <div class="spHero"><span class="eyebrow">ECLIPSE · v${e(env.version)}</span><h2>${state}</h2><div class="spHeroStats">${version ? 'v' + e(version) + ' · ' : ''}${u.supported ? t('Signed releases from GitHub', 'Signierte Releases von GitHub') : t('Automatic installation is disabled in this build.', 'Die automatische Installation ist in diesem Build deaktiviert.')}</div></div>
  ${u.error ? `<p class="sysError" role="alert">${e(updateError(u.error, t))}</p>` : ''}
  ${u.deferred || (staged && skyuse?.blocked) ? notice(t('Eclipse can reopen after SkyUse is idle.', 'Eclipse kann neu starten, sobald SkyUse frei ist.')) : ''}
  ${
    version
      ? `<div class="spread packageRow"><span>${e(staged ? t('Signature verified', 'Signatur geprüft') : t('New stable release', 'Neue stabile Version'))} · v${e(version)}</span>
  ${staged ? button('update-apply', t('Install & reopen', 'Installieren und neu öffnen'), 'download', 'primary small', skyuse?.blocked || skyuse?.busy || skyuse?.working ? 'disabled' : off) : button('update-download', t('Download', 'Laden'), 'download', 'primary small', off)}</div>`
      : ''
  }
  <div class="updateModes">${rows
    .map(
      ([
        key,
        title,
        desc,
      ]) => `<button data-act="update-policy" data-value="${key}" aria-pressed="${key === u.mode}" ${off}>
    <span class="radio">${key === u.mode ? icon('check', 14) : ''}</span><span><strong>${e(title)}</strong><small>${e(desc)}</small></span></button>`,
    )
    .join('')}</div>
  ${u.approval && auto ? notice(t('Debian may request administrator authorization. Eclipse will not approve it for you.', 'Debian kann Administratorrechte anfordern. Die Bestätigung erfolgt über das Betriebssystem.')) : ''}
  ${notice(t('When enabled, checks run shortly after launch and every 6 hours. Updates preserve profiles, saved settings and running model servers.', 'Eclipse prüft kurz nach dem Start und alle 6 Stunden, sofern aktiviert. Das Update betrifft nur die App. Profile, Einstellungen und laufende Modelldienste bleiben erhalten.'), 'lock')}
  </section>`
}
