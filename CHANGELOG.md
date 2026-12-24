# Changelog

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
