# Changelog

## 0.5.1

- Resume sharing the selected decision model after a temporary outage, including across an Eclipse restart. Clients receive a fresh connection only after the same model passes verification.
- Show **Reconnecting** in the bar and let users cancel with **Disconnect**. Keep manual stops, gaming pauses and removed NVIDIA pairings in effect. Recovery never launches a model.
- Test the Windows upgrade from 0.5.0 and cover interrupted health checks, late replies, model identity changes and cancellation.

## 0.5.0

- Select NVIDIA Nemotron Decision, Clef Flash or an exact local vLLM model in the same decision picker. The bar shows one selection with its compatible clients. Model capabilities and account-specific connections stay in local settings.
- Let Eclipse manage the lifecycle and publish one short-lived, credential-free connection for local clients. Preserve independently managed services when switching and revoke the connection on stop.
- Add a cache-only Clef recipe for N1X, retain optional NVIDIA pairing with chat and remove the dependency on client-specific configuration files and YAML parsing.
- Keep the connection alive when closing to the tray. Use **Quit Eclipse** to disconnect clients and exit. Give long labels in the bar settings room at high display scaling.
- Update managed Windows installations of SkyUse independently. Use its own policy and verified installer, defer while sessions are active and keep Eclipse open during a client update.

## 0.4.1

- Count ready services by role and report mismatched model IDs consistently in the overview, library and bar.
- Show shared image and motion inputs on one card for a matching Windows client connection. Distinguish an idle on-demand service from an active one.

## 0.4.0

- Group chat, text and vision decisions, embeddings and custom vLLM services in one model library. Follow the first served ID or track a fixed ID. Set a short label and pin connections across profiles.
- Restore the bar's native right-click menu with adjustable transparency, visible items, compact mode, screen controls and always on top. Shift+F10 opens the same options.
- Display the model used by SkyUse inside Decision. The N1X settings identify NVIDIA Decision explicitly and distinguish a disabled partner, a regular exit and a reported wait for GPU memory.
- Keep display metadata local. Existing settings load without migration. Pinned secondary connections receive status probes while the bar is visible.

## 0.3.0

- Discover vLLM APIs, WSL, managed hosts and existing services with Codex or Claude Code. Review and add several connections in one step. Existing profiles keep their settings and IDs.
- Distinguish SkyUse vision status from the NVIDIA Decision text model on Windows. The optional strip item shows verified service readiness, on-demand operation and custom or external configurations without starting a session.
- Check stable releases automatically, on notification or manually. Both the update manifest and the platform package require version-bound signatures. Automatic installation waits for the next desktop launch. Debian installation needs confirmation.
- Add a Linux AppImage and a universal macOS update archive. Users on 0.1 and 0.2 need to install an updated package once.

## 0.2.0

One public application now covers both standard vLLM hosts and an optional Windows RTX Spark N1X profile.

- Detect N1X during Windows setup. Attach a compatible supervisor or prepare pinned ARM64 vLLM workers in a WSL user's home.
- Configure Qwen 4 NVFP4, Mistral 5 Nano MXFP4 and NVIDIA Decision NVFP4. Pair either chat model with Decision, pause for gaming or keep a manual stop in effect.
- Preview memory needs and adjust context, SSD embedding offload, vision, decoding and concurrency. Measure first visible text and total response time in a chat trial.
- Read live Windows GPU segments, RAM, clocks, temperature and power state. Customize bar density, transparency, screen and visible controls. Import legacy bar preferences without importing credentials.
- Use `--bar` and `--profiles` to navigate within a single instance. Launch with `--tray` to hide the window once. The compact N1X bar uses 56 logical pixels of height.
- Keep supervisor-managed chat and Decision workers out of the generic existing-service controls.
- Qwen's standalone recipe uses a pinned, hash-verified processor. See [runtime requirements](docs/spark-runtime.md) and [security](SECURITY.md) before preparation.

First use creates a per-user profile file or extends it on save. Older versions do not understand the N1X profile or its display settings. Stop standalone workers with a compatible version before removing the profile or uninstalling.

## 0.1.0

First public desktop release.

- Movable compact bar, screen selection, service overview and English/German client.
- WSL 2, local Linux and SSH host management for vLLM.
- Separate API and host controls for existing Docker and systemd services.
- Model discovery, profile-specific serving limits and optional CPU offload.
- Interactive Codex and Claude Code setup through official CLIs.
- Per-user Windows installer with connection and assistant preferences.
