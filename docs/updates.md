# Updating Eclipse

Users of 0.1 and 0.2 should install the [latest desktop package](https://github.com/adrianweidig/eclipse-vllm/releases/latest) once over their existing installation. Keep the same OS user account and application data directory. On macOS, move the app to a writable Applications directory before launching it. Linux AppImage users should keep the executable on a writable filesystem.

## Choose a policy

Open **Updates** from the sidebar or the welcome screen. Eclipse checks for stable releases while the app runs.

| Mode | Checks | Download and installation |
| --- | --- | --- |
| Automatic (default) | About 30 seconds after launch and every six hours | Download a newer, verified package in the background. Install on the next launch, or select **Install & reopen**. Debian packages require a manual installation action. |
| Notify me | Same schedule | Choose **Download**, then **Install & reopen**. |
| Manual | **Check now** only | Download and install on request. |

Changing to a nonautomatic policy cancels a pending automatic installation and discards the staged files. If an installer fails or is cancelled, Eclipse avoids a restart loop. Review the status and retry explicitly. A corrupt policy file disables background checks until a valid policy is selected.

An Eclipse package updates the desktop application only. Running model servers, containers, WSL files, model weights and client installations stay in place. On Windows, Eclipse 0.5.0 and later postpone a restart if SkyUse signals an active session or installation. A verified package stays staged for the next eligible launch or **Install & reopen**. During an app restart the [decision connection](decision-models.md) must pass a fresh check. Save edits and finish interactive setup before restarting. In-memory API keys expire on exit.

## SkyUse on Windows

Open **Updates → SkyUse** when the managed Windows client is installed. The tab shows the version on disk. **Check SkyUse** queries stable releases without installing. **Update SkyUse** asks for confirmation and invokes the client’s own updater, which checks the release again. Eclipse never installs SkyUse on a machine that lacks it. A missing or unrecognized managed inventory disables these controls.

**Automatic SkyUse updates** controls the same preference as the SkyUse installer and CLI. Changing it affects both programs. An absent, disabled or malformed preference prevents automatic checks by Eclipse. You can keep Eclipse updates manual while SkyUse is automatic, or the reverse. To disable both background checks, select **Manual** for Eclipse and turn off **Automatic SkyUse updates**.

In release builds the primary Eclipse process checks eligibility after 30 seconds and every minute thereafter, even with its window hidden. It respects the client’s shared 15-minute interval. Active control, observation, microphone and installation sessions defer the operation. SkyUse rechecks idleness before applying an update and owns the cross-process lock. A deferred attempt can retry on a subsequent idle check. A manual installation that had to wait can be retried from this tab.

SkyUse verifies the stable package digest and GitHub build attestation. Install PowerShell 7 and GitHub CLI in their supported locations and configure GitHub CLI for attestation verification. Existing client processes can keep their loaded code until they reconnect. Eclipse does not restart clients or model services. Closing Eclipse leaves SkyUse’s own on-use checks available.

## Storage and verification

- The configuration directory for `io.github.adrianweidig.eclipse-vllm` holds `profiles.json` and a separate `updates.json` preference. The updater does not rewrite user profiles. The OS app cache holds a small `updates/` directory with the pending package, signed metadata and any installation attempt marker.
- The [native updater](../src-tauri/src/updates.rs) obtains `latest.json` and `latest.json.sig` via HTTPS from the official GitHub release. Standard network information such as your IP address is visible to the hosting service. No profile, token, model status or host inventory is included. Only GitHub release hosts are allowed for redirects.
- The signed index binds a stable version to the exact platform URL and package signature. Eclipse rejects invalid signatures, unsupported builds and unrelated paths. It only accepts versions newer than the running app. It verifies the staged bytes again before installation with the [Tauri updater](https://v2.tauri.app/plugin/updater/). Pre-release versions are excluded.
- Official packages include Windows NSIS x64 and ARM64, a universal macOS DMG with a matching app update archive, and Linux x86-64 AppImage and Debian packages. The Mac archive is for the updater. Install the DMG manually the first time. Debug and unsupported builds disable self-installation.
- The update key establishes continuity after the first trusted installation. It is separate from Windows publisher certificates and Apple notarization. Verify your initial package using a trusted source. `SHA256SUMS.txt` helps detect incomplete downloads but cannot independently authenticate the publisher.

## Recovery

If a check fails, the current app remains usable. Check connectivity, available storage, package permissions and the official release. Use **Check now** to retry. If necessary, close Eclipse and remove only its staged `updates/` cache, or reinstall a trusted current package. Leave the user configuration directory in place. If release authenticity is in doubt, switch to **Manual** and follow [SECURITY.md](../SECURITY.md). Older clients may reject newer profile fields. Do not remove profiles to force a downgrade.

## Publish a release

1. Review the source, dependencies, packaging workflow and exact commit. Set matching stable versions in the package metadata, lockfiles, Rust manifest and Tauri configuration. Build all packages from that one revision. CI has read-only repository access and receives no signing key.
2. On a trusted Windows signing machine use PowerShell 7 and the pinned Tauri CLI. For a **new distribution only**, initialize a fresh key with `./scripts/Sign-Release.ps1 -Initialize` before building and embed the public key in `src-tauri/tauri.conf.json`. The private key is protected for the current Windows user with DPAPI under `%LOCALAPPDATA%/Eclipse vLLM Signing`. Anyone executing code in that account may be able to sign as the publisher. Isolate that account. Losing access to it can require a new trusted manual installation. Never create a new key during an ordinary release.
3. Stage only the six reviewed binaries. Prefix each with `Eclipse-vLLM-<version>-`. Use the suffixes `windows-arm64-setup.exe`, `windows-x64-setup.exe`, `linux-amd64.deb`, `linux-amd64.AppImage`, `macos-universal.dmg` and `macos-universal.app.tar.gz`. Check archive contents, architectures and hashes against the build.
4. Sign and verify on the trusted machine.

```powershell
./scripts/Sign-Release.ps1 -Directory $release
$env:ECLIPSE_RELEASE_DIR = $release
cargo test --locked --manifest-path src-tauri/Cargo.toml updates::tests::signed_packages -- --ignored
```

5. Publish the six binaries, detached signatures, signed index and checksums as a single stable GitHub release. Confirm the tag points to the reviewed commit. Check the public asset digests. Repeat the signature test with `ECLIPSE_CHECK_PUBLIC=1` to fetch the public index against the downloaded packages.

**Forks.** Before distribution replace the application identifier, the release repository in the signing script, the updater constants and Tauri configuration, and the public key. Update names, URLs and tests together. Otherwise a fork could receive upstream updates. Never add keys, account files or user configuration to the repository or release.
