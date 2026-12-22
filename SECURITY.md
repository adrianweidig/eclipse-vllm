# Security policy

## Reporting

Please use [private vulnerability reporting](https://github.com/adrianweidig/eclipse-vllm/security/advisories/new). Include the Eclipse version, client OS, transport, impact and the smallest safe reproduction. Please remove host names, API keys, model prompts, command lines and credentials. If private reporting is unavailable, open a public issue asking for a private channel without disclosing the vulnerability.

Security fixes target the latest published release and the main branch. This is a volunteer project without a guaranteed response time.

## Trust boundaries

- Eclipse is a single-user desktop client. Protect the desktop account, its executable search path, SSH configuration, Docker daemon and chosen hosts. Docker access is powerful. Only connect machines you administer or have explicit permission to control.
- The webview bundles local files and uses an allowlisted command interface. It has no shell or file-system plugin. A managed SSH connection runs a bundled, inspectable Python helper on the chosen host. Host keys must already be verified. No password collection or automatic key acceptance.
- A linked API and a host controller are independent. Verify that the service you select belongs to that API before confirming an action. External Docker containers and systemd services must pass identity checks on the host. Eclipse never removes those services.
- Prefer a tunnel or an authenticated reverse proxy. Use HTTPS for network endpoints. HTTP is accepted only on loopback. Keep the underlying vLLM TCP port private. The vLLM API key does not protect all operational routes.
- Managed launches bind an unauthenticated service to loopback. Other accounts or processes sharing the same network namespace can use that port. Use a dedicated trusted host or provide separate isolation on shared systems.
- Secrets entered in the API-key field stay in the app process for the session and are excluded from profile files, assistant briefs and SSH requests. Choose trusted endpoints. Do not put credentials in profile names, aliases or URL fields. The OS may still capture process memory in swap or crash dumps.
- Setup assistance is optional and user-initiated. Running the official CLI may transmit the displayed brief and further context to a provider. Review its account, billing mode, permissions, local plugins and any command before accepting changes. The desktop app does not intercept OAuth or replace the CLI's consent prompts.
- Download only trusted weights and images. A model ID or image name alone does not establish safety. The built-in launcher does not enable remote model code. Use pinned images. Never place secrets in the model cache.
- Public builds have no embedded signing identity. Verify release checksums independently. A checksum demonstrates integrity relative to that manifest, not publisher identity.
