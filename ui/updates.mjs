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
export function updateView({ t, env, updates: u, button, notice }) {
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
  return `<section class="updatesPage"><div class="spread"><h2>Updates</h2>${button('update-check', t('Check now', 'Jetzt prüfen'), 'refresh', 'small', off)}</div>
  <div class="spHero"><span class="eyebrow">ECLIPSE · v${e(env.version)}</span><h2>${state}</h2><div class="spHeroStats">${version ? 'v' + e(version) + ' · ' : ''}${u.supported ? t('Signed releases from GitHub', 'Signierte Releases von GitHub') : t('Automatic installation is disabled in this build.', 'Die automatische Installation ist in diesem Build deaktiviert.')}</div></div>
  ${u.error ? `<p class="sysError" role="alert">${e(updateError(u.error, t))}</p>` : ''}
  ${
    version
      ? `<div class="spread packageRow"><span>${e(staged ? t('Signature verified', 'Signatur geprüft') : t('New stable release', 'Neue stabile Version'))} · v${e(version)}</span>
  ${staged ? button('update-apply', t('Install & reopen', 'Installieren und neu öffnen'), 'download', 'primary small', off) : button('update-download', t('Download', 'Laden'), 'download', 'primary small', off)}</div>`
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
