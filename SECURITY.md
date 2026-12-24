# Security policy

## Reporting

Please use [private vulnerability reporting](https://github.com/adrianweidig/eclipse-vllm/security/advisories/new). Include the Eclipse version, client OS, transport, impact and the smallest safe reproduction. Please remove host names, API keys, model prompts, command lines and credentials. If private reporting is unavailable, open a public issue asking for a private channel without disclosing the vulnerability.

Security fixes target the latest published release and the main branch. This is a volunteer project without a guaranteed response time.

## Trust boundaries

- Eclipse is a single-user desktop client. Protect the desktop account, its executable search path, SSH configuration, Docker daemon and chosen hosts. Docker access is powerful. Only connect machines you administer or have explicit permission to control.
- The webview bundles local files and uses an allowlisted command interface. It has no shell or file-system plugin. A managed SSH connection runs a bundled, inspectable Python helper on the chosen host. Host keys must already be verified. No password collection or automatic key acceptance.
- A linked API and a host controller are independent. Verify that the service you select belongs to that API before confirming an action. External Docker containers and systemd services must pass identity checks on the host. Eclipse never removes those services.
- Prefer a tunnel or an authenticated reverse proxy. Use HTTPS for network endpoints. HTTP is accepted only on loopback. Keep the underlying vLLM TCP port private. The vLLM API key does not protect all operational routes.
- Generic managed launches bind an unauthenticated service to loopback. Other accounts or processes sharing the same network namespace can use that port. Use a dedicated trusted host or provide separate isolation on shared systems.
- Secrets entered in the API-key field stay in the app process for the session and are excluded from profile files, assistant briefs and SSH requests. Choose trusted endpoints. Do not put credentials in profile names, aliases or URL fields. The OS may still capture process memory in swap or crash dumps.
- Setup assistance is optional and user-initiated. Running the official CLI may transmit the displayed brief and further context to a provider. Review its account, billing mode, permissions, local plugins and any command before accepting changes. The desktop app does not intercept OAuth or replace the CLI's consent prompts.
- Download only trusted weights and images. A model ID or image name alone does not establish safety. The generic launcher leaves remote model code disabled. Use pinned images. Never place secrets in the model cache.
- The first installation establishes trust. Windows binaries have no Authenticode publisher certificate. The Mac app is ad hoc signed and lacks Apple notarization. Verify downloads independently. A checksum checks integrity relative to a manifest.
- Starting with 0.3, the app verifies the update index and installer with an embedded public key. Both signatures must authenticate the same stable version. Automatic checks send requests to GitHub and its release storage, without an account or profile data. Choose **Manual** before the first background check to disable them. See [the update policy](docs/updates.md).
- An AI connection proposal is untrusted data. Only a bounded list of typed, validated fields can become new profiles. Confirm the origin, service and SSH alias in the preview. Neither a name nor a service listing authenticates the target. An accepted first profile triggers a normal status check, which can run the standard helper over SSH. Existing credentials and profile IDs are never imported from the proposal.
- On Windows, the optional SkyUse display reads the installed configuration and polls only loopback model lists. It never authenticates, follows redirects, calls remote image endpoints or controls SkyUse. An exact model ID confirms what the API advertises. It cannot establish GPU residency, ownership or an active request. Unknown model names and endpoint addresses are withheld from the display.

## Model cards

The **Models** view stores role, alias, selected model ID and pin state locally. Pinning a saved connection opts it into periodic status checks while the bar is visible, including the normal SSH helper or API authentication for that connection. **Check all** probes every saved profile. A pin cannot start or stop a model. A selected model ID applies to status only. Service actions affect the whole linked service.

## Optional Windows RTX Spark profile

- **Existing supervisor.** This is an opt-in adapter for the current Windows user's local installation. It verifies installation markers, account, session and listener processes before using the original credentials. It trusts the existing supervisor, WSL relay and their environment. The relay check does not authenticate the Linux process behind it. Keep local services and WSL accounts under your control.
- **Standalone WSL.** The helper selects the default local Docker context and only manages profile-labeled workers. The profile uses random per-user bearer credentials, IPv4 loopback bindings and authenticated middleware. Docker access carries significant host privileges. Other processes under your own account, a Docker administrator or a compromised container may still have access to sensitive information. Never expose the raw ports to a network.
- **Model dependencies.** Review the [pinned recipes and Qwen exception](docs/spark-runtime.md#choose-a-model). Only the standalone Qwen recipe enables the Transformers custom-code flag. Its three processor modules are fetched from one fixed revision, verified against embedded SHA-256 digests and rechecked before launch. The worker has a read-only model directory and Hugging Face offline mode. It is still executable code from an external publisher. Offline mode does not create a network sandbox.
- **Local data.** The profile file and any setup briefs can include host or model identifiers. Keep AppData and the WSL home private. Copying an API key places it on the Windows clipboard. Eclipse requests exclusion from clipboard history and cloud sync. Other applications can still read it. Clear it after use. Trial input and output are kept out of the Eclipse profile file. Model services, clients and OS logging have independent retention policies.
