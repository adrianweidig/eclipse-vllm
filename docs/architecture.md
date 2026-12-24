# Architecture

Eclipse is a single-user Tauri desktop application. It has no cloud control plane, installer daemon, analytics endpoint or local management web server.

```text
Bundled HTML, CSS and JavaScript
        │ typed Tauri commands
        ▼
Rust desktop process
        ├── profiles.json and desktop placement
        ├── signed GitHub release index → verified OS package → local staging
        ├── optional SkyUse configuration → loopback model lists only
        ├── RTX Spark N1X → installed Windows supervisor or per-user WSL helpers
        ├── HTTPS / loopback HTTP → vLLM metadata and metrics
        ├── stdin → SSH, WSL or local Linux → python3 -I - → Docker or systemd
        └── reviewed brief → user's terminal → Codex or Claude Code
```

| Component | Responsibility |
| --- | --- |
| [Profile schema](../src-tauri/src/profile.rs) | Validation, allowed origins, service selections and atomic saves |
| [API reader](../src-tauri/src/api.rs) | Bounded, redirect-free metadata reads and optional Prometheus metrics |
| [Transport](../src-tauri/src/host.rs) | Fixed SSH/WSL arguments, execution timeouts, JSON transfer and host suggestions |
| [Linux helper](../src-tauri/host.py) | Model cache, GPU sample, vLLM identity, managed container ownership and pre-existing service controls |
| [CLI hand-off](../src-tauri/src/assistant.rs) | CLI detection, interactive login, setup brief and terminal launch |
| [Connection proposals](../src-tauri/src/discovery.rs) | Bounded, per-session schema and profile validation before [append-only import](../ui/connections.mjs) |
| [SkyUse visibility](../src-tauri/src/skyuse.rs) | Windows-only observation of the configured local model, its API status and live defaults |
| [Model cards](../ui/model-cards.mjs) | Group by role, require an exact ID for a pinned model, keep display preferences out of host commands and route the native context menu |
| [Desktop updates](../src-tauri/src/updates.rs) | Signed releases, policy, verified staging and installation with a restart-loop guard |
| [Desktop](../src-tauri/src/desktop.rs) | Monitor work areas, scaling, tray and compact mode |
| [RTX Spark controller](../src-tauri/src/spark.rs) | Saved profile lookup, operation allowlist, private clipboard handling and versioned WSL bootstrap |
| [Supervisor adapter](../src-tauri/src/supervisor.rs) | Windows process checks, fixed local routes and filtered live status |
| [Standalone N1X runtime](../src-tauri/spark/main.py) | Local settings, download receipts, container identity and paired startup |
| [Interface](../ui/app.mjs) | English/German setup, confirmation prompts, profile selection and dashboard |

Eclipse periodically checks the active profile. While the bar is visible, extra pinned profiles are checked about every 30 seconds. The service list uses explicit bounded fan-out. A Windows or SSH probe can wake the WSL distribution or contact the configured host, even if the vLLM server is stopped. Probes never issue a model start or a completion request.

A managed launch uses a per-profile UUID in both the Docker name and label. An attached service uses a separate action path that has no create or remove operations. The two paths have different ownership rules. Host APIs and machine setup are intentionally separate from the desktop assistant's own inference provider.

## N1X ownership

A library can have one local Spark profile alongside the other connections. Both modes use the same [settings](../ui/spark.mjs) and [controls](../ui/spark-controls.mjs). No general API profile can select Spark as a service controller. The generic Docker adapter filters containers with either runtime's ownership label to avoid a second power switch for the same workers.

The supervisor adapter keeps the current controller authoritative. It reads the live service state and imports only supported appearance preferences on request. The standalone adapter stages a fixed, versioned set of helper modules in the selected WSL user's home. Requests are JSON sent over standard input. A lock serializes changes. A separate lock lets a transfer be canceled. Paired startup verifies that the chat container still belongs to the current request before starting Decision. A manual stop clears the pending partner.

Windows reads telemetry from WDDM, NVML and native memory and power APIs as needed. The GPU counters share a worker. The standalone display lease requires AC power and active work and expires without renewal. The existing supervisor keeps its own power policy. No device readings, credentials, personal routes, account data or model weights are bundled.

## Optional client associations

SkyUse manages its vision service independently. On Windows the native adapter checks the local model list and, when available, the optional motion profile. A validated supervisor binding annotates the existing NVIDIA Decision card. A custom local binding is matched against saved API profiles with an explicit served ID. Only previously known Eclipse profile IDs and assignment flags reach the webview. A connection edit invalidates the association until it is checked again.

A shared System One profile has to match the enabled vision service by exact numeric loopback origin, model ID and protocol. Eclipse combines the two uses on one card. This is display metadata. It adds no model process, inference traffic or permission to manage SkyUse. The adapter does not inspect requests or sessions. The existing model probes remain authoritative for readiness.
