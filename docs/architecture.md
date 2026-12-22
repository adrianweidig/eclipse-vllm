# Architecture

Eclipse is a single-user Tauri desktop application. It has no cloud control plane, installer daemon, analytics endpoint or local management web server.

```text
Bundled HTML, CSS and JavaScript
        │ typed Tauri commands
        ▼
Rust desktop process
        ├── profiles.json and desktop placement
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
| [Desktop](../src-tauri/src/desktop.rs) | Monitor work areas, scaling, tray and compact mode |
| [Interface](../ui/app.mjs) | English/German setup, confirmation prompts, profile selection and dashboard |

Only the active profile is periodically checked. The service list uses explicit bounded fan-out. A Windows or SSH probe can wake the WSL distribution or contact the configured host, even if the vLLM server is stopped. Probes never issue a model start or a completion request.

A managed launch uses a per-profile UUID in both the Docker name and label. An attached service uses a separate action path that has no create or remove operations. The two paths have different ownership rules. Host APIs and machine setup are intentionally separate from the desktop assistant's own inference provider.

The public application accepts different hardware and model IDs through its configuration. Device-specific tuning, local account data, certificates, private routes, unrelated agents and model weights are excluded.
