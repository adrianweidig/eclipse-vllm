<p align="center"><img src="ui/eclipse.png" width="88" alt="Eclipse"></p>
<h1 align="center">Eclipse — vLLM Control Bar</h1>
<p align="center">Start a model in WSL, restart a vLLM service on a DGX Spark and watch the queue from your desktop.</p>

<p align="center">
  <a href="https://github.com/adrianweidig/eclipse-vllm/releases/latest"><img alt="Latest release" src="https://img.shields.io/github/v/release/adrianweidig/eclipse-vllm?style=flat-square&amp;color=ff986c"></a>
  <a href="https://github.com/adrianweidig/eclipse-vllm/actions/workflows/ci.yml"><img alt="Checks" src="https://github.com/adrianweidig/eclipse-vllm/actions/workflows/ci.yml/badge.svg"></a>
  <a href="LICENSE"><img alt="MIT" src="https://img.shields.io/badge/license-MIT-93b6fa?style=flat-square"></a>
  <a href="https://github.com/adrianweidig/eclipse-vllm/releases"><img alt="Downloads" src="https://img.shields.io/github/downloads/adrianweidig/eclipse-vllm/total?style=flat-square&amp;color=baa5fc"></a>
</p>

<p align="center"><a href="https://github.com/adrianweidig/eclipse-vllm/releases/latest"><b>Download Eclipse</b></a> · <a href="README.de.md">Deutsch</a> · <a href="docs/setup.md">Setup guide</a> · <a href="SECURITY.md">Security</a> · <a href="CONTRIBUTING.md">Build from source</a></p>

![Eclipse dashboard with a remote vLLM profile](assets/dashboard.png)

Eclipse is a free, open-source desktop client for **vLLM**. Keep the compact bar on a second screen, move it by dragging its logo and open the dashboard to change the active profile. Each profile links a service to a host and, optionally, a separate API address. Your desktop can be different from the machine that runs inference.

<p align="center"><img src="assets/bar.png" alt="Eclipse compact bar showing model name, queue depth, GPU load and controls"></p>

## Choose the right connection

| What you have | Profile | Controls |
| --- | --- | --- |
| A Windows PC with WSL 2 and a supported NVIDIA GPU | Windows + WSL 2 | Discover the cache, configure, start, stop and restart |
| Linux with NVIDIA Container Toolkit | Linux + Docker | Same managed controls on the local host |
| A DGX Spark or a Linux GPU server | Remote via SSH | Manage Docker on the remote host. Copy a tunnel command for other clients |
| A running vLLM server with a known URL | Existing vLLM API | Detect models, requests and KV cache. Link SSH, WSL or Linux for service control |
| A Mac with an external GPU server | SSH or API, optionally with SSH control | Control inference on the Linux host from macOS |

Windows, Linux and macOS are **client** platforms. The managed launcher targets NVIDIA GPUs on Linux. It uses Docker, a private loopback port and an explicit vLLM image. Compute compatibility depends on the selected GPU, driver, image and model. There is no bundled model or hosted inference subscription.

## First launch

1. Download your platform's package from [Releases](https://github.com/adrianweidig/eclipse-vllm/releases/latest) and check it against the published SHA-256 manifest. The Windows installer is per user. Initial releases have no third-party publisher signature or Apple notarization.
2. Select a connection. With SSH, first verify the host key independently and make sure your SSH alias works without an interactive password prompt.
3. For an existing service, enter the URL and choose **Service control**. Pick a Docker container or a systemd unit using **Find vLLM services**. Verify that the service actually belongs to that API. Save and check the profile.
4. For a new instance, choose **Model & memory**. Enter a public Hugging Face model ID or choose a model found in the cache. Review the memory budget and context before selecting **Start model**. Initial downloads can be large.
5. Add more profiles and use **Services** to check them together. Changing the selected profile never starts or stops a model by itself.

![Eclipse connection setup](assets/setup.png)

## Existing services

An inference endpoint cannot bring itself back up once the server process has stopped. Eclipse keeps service control independent of the API, so the start button works even when the API is offline. External services keep their existing launch settings. Eclipse does not recreate or delete them.

- **Docker** supports named, persistent containers using official vLLM or NVIDIA vLLM images. Auto-removed containers are excluded.
- **systemd** supports system and user services with a direct vLLM executable or the supported Python entry point. The current account must already have permission to control the unit. No automatic sudo.
- **API only** is an explicit choice when you have no host permissions. Select **Link service** later to add power controls. If Eclipse detects an external server on a managed port, the same button opens a separate profile with the host prefilled.

![Linking an API to a service over SSH](assets/link-service.png)

![Eclipse service list](assets/services.png)

Screenshots show the actual interface using [synthetic test data](tests/ui_smoke.py). The numbers are illustrative.

## Optional AI-assisted setup

Choose **Codex** or **Claude Code** in the Windows installer or under **Setup assistant**. Install the vendor's official CLI separately. Check its login, sign in through its own terminal if necessary, review the generated brief and explicitly open the interactive session. You can also copy the brief to your preferred assistant.

The CLI may use a subscription or a separate billing method depending on your account. Eclipse does not provide an AI subscription, read OAuth tokens or run an unattended admin agent. The assistant can prepare Docker, GPU access and vLLM with your approval. Afterward, use **Save & check** in Eclipse to verify the result.

## What stays local

Eclipse persists profile settings and display preferences on your desktop. API keys entered in the password field are session-only. SSH uses your existing OpenSSH configuration. Managed hosts run [a short Python helper](src-tauri/host.py) over standard input on request. No permanent Eclipse service is installed on the server.

Read [the trust boundaries](SECURITY.md) before connecting a machine. In particular, keep the vLLM port private and use a tunnel or secure reverse proxy. [vLLM's security guidance](https://docs.vllm.ai/en/stable/usage/security/) explains the limits of API-key protection.

## Project

[Setup and troubleshooting](docs/setup.md) · [Architecture](docs/architecture.md) · [Contributing](CONTRIBUTING.md) · [Changelog](CHANGELOG.md) · [License](LICENSE)

MIT licensed. Free to use, modify, redistribute and use commercially with the license notice. Models, container images, dependencies and external services retain their own licenses and terms. Eclipse is an independent project. It is not affiliated with the Eclipse Foundation, the vLLM project, NVIDIA, OpenAI or Anthropic.
