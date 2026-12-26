<p align="center"><img src="ui/eclipse.png" width="88" alt="Eclipse"></p>
<h1 align="center">Eclipse — vLLM Control Bar</h1>
<p align="center">Control local and remote vLLM from Windows, macOS or Linux. Connect your own API, manage a server over SSH or use the optional RTX Spark N1X profile.</p>

<p align="center">
  <a href="https://github.com/adrianweidig/eclipse-vllm/releases/latest"><img alt="Latest release" src="https://img.shields.io/github/v/release/adrianweidig/eclipse-vllm?style=flat-square&amp;color=ff986c"></a>
  <a href="https://github.com/adrianweidig/eclipse-vllm/actions/workflows/ci.yml"><img alt="Checks" src="https://github.com/adrianweidig/eclipse-vllm/actions/workflows/ci.yml/badge.svg"></a>
  <a href="LICENSE"><img alt="MIT" src="https://img.shields.io/badge/license-MIT-93b6fa?style=flat-square"></a>
  <a href="docs/spark-runtime.md"><img alt="RTX Spark N1X profile" src="https://img.shields.io/badge/RTX%20Spark-N1X-9bcb7b?style=flat-square"></a>
  <a href="https://github.com/adrianweidig/eclipse-vllm/releases"><img alt="Downloads" src="https://img.shields.io/github/downloads/adrianweidig/eclipse-vllm/total?style=flat-square&amp;color=baa5fc"></a>
</p>

<p align="center"><a href="https://github.com/adrianweidig/eclipse-vllm/releases/latest"><b>Download Eclipse</b></a> · <a href="README.de.md">Deutsch</a> · <a href="docs/setup.md">Setup guide</a> · <a href="SECURITY.md">Security</a> · <a href="CONTRIBUTING.md">Build from source</a></p>

<p align="center"><img src="assets/models-bar.png" alt="A chat service on a DGX Spark and a separate pinned vision model. Example data."></p>

Eclipse is a free, open-source desktop client for **vLLM**. Keep the compact bar on a second screen, move it by dragging its logo and open the dashboard to change the active profile. Each profile links a service to a host and, optionally, a separate API address. Your desktop can be different from the machine that runs inference.

## Bring your own vLLM models

Open **Models → Connect model** to add an API, a managed host or an existing service. Choose **Chat**, **Decision model**, **Embeddings** or **Other**. Automatic grouping uses the model ID as a hint. You can override it at any time.

![An SSH server and an independent API in one library, with example data](assets/catalog.png)

Each connection has a display card. Track a particular served ID or follow the first ID the server reports. A pinned card stays on the bar across profile changes. An exact match is required for a fixed ID to show **Ready**. Open a card to select its connection. Starting or stopping a service is a separate action.

Right-click anywhere on the bar for transparency, visible items, compact mode, always on top, screen selection and centering. **Customize bar** includes a continuous 0–75% transparency control. You can also press **Shift+F10** while the bar has focus.

Use **X** to keep Eclipse running in the system tray and renewing the shared connection. Click its tray icon to restore the window. Without a tray icon, the window stays accessible in a minimized state. **Quit Eclipse** in the menu closes the app and withdraws the connection. Model services keep running.

<details><summary>See the model library and custom display settings</summary>

![Pin a model, choose an ID and set a short label](assets/card-settings.png)

</details>

## Built on a 128 GB RTX Spark N1X laptop

The optional **RTX Spark N1X** profile was developed on the [ASUS ProArt P16 H7607](https://www.asus.com/laptops/for-creators/proart/proart-p16-h7607/techspec/). Choose it in the Windows installer or add it later with **+**. The same installer also supports ordinary WSL and remote profiles.

![N1X controls for chat, text decisions, vision and memory meters](assets/spark-bar.png)

![RTX Spark N1X dashboard with Mistral and NVIDIA Decision running together, using example telemetry](assets/spark.png)

| What you want to do | In Eclipse |
| --- | --- |
| Serve a long document | Pick **Qwen 4 NVFP4** or **Mistral 5 Nano MXFP4**, then select 8K through 1M context. Preview the memory estimate as you change SSD embedding offload, parallel requests and speculative decoding. |
| Rank alternatives while chat stays loaded | Turn on **Pair NVIDIA with chat**. NVIDIA Nemotron Decision NVFP4 also runs on its own. Test choices, yes/no or an ordered scale. |
| Free up the GPU for a game | **Gaming** pauses managed N1X workers. After resuming, choose the decision connection for clients again. **Stop N1X models** keeps the managed engines off until the next explicit start. |
| Work on another screen | Drag the logo, hide individual models or meters, adjust transparency and keep the bar on top. |

<p align="center"><a href="assets/spark-model.png"><img src="assets/spark-model.png" width="49%" alt="Mistral context, SSD offload, vision and memory estimate"></a> <a href="assets/spark-appearance.png"><img src="assets/spark-appearance.png" width="49%" alt="Select the screen and visible controls"></a></p>

**Already running a compatible Windows supervisor?** Connect it and optionally import its bar settings once. **Starting fresh?** Use a regular WSL 2 user with local Docker and NVIDIA GPU access. **Prepare** downloads pinned files after confirmation. **Start** loads the model. Qwen uses three hash-verified Python modules for text and vision. Read the [N1X setup, requirements and test coverage](docs/spark-runtime.md) first.

The [N1X family](https://www.nvidia.com/en-us/products/rtx-spark/specifications/) includes different memory configurations. The recipes target the 128 GB model. Windows shared GPU memory overlaps system RAM. Eclipse displays the segments separately. Context and concurrency share a cache budget, so a 1M window is not a promise of 1M tokens for each simultaneous request.

## One decision model for local clients

Open **Decisions** to select the service that local clients can use.

Pick **NVIDIA Nemotron Decision** for text choices and motion facts or **Clef Flash** for the same tasks plus image input. Each model has its own protocol and inputs. **Use** connects a running model. **Start** loads a managed service after its checks pass. Only the model marked **Active · Ready** is shared with compatible clients such as SkyUse. An existing client configuration takes precedence.

![One active decision model and two choices, using example data](assets/decisions.png)

During an outage the bar shows **Reconnecting**. Eclipse pauses sharing and keeps checking the selected service, even in the tray. Sharing resumes when the same model passes verification. **Disconnect**, **Stop** and **Gaming** cancel reconnection. Recovery never starts a model.

**Bring your own service.** Select an exact local vLLM model ID, set its role to **Decision model** and configure the actual protocol and inputs. The bar shows one selector. Connecting, disconnecting and controlling the service are separate operations. The optional N1X Clef launcher requires a locally cached image and weights.

[Set up your model and read the client contract](docs/decision-models.md) · [See the settings](assets/decision-settings.png)

## Choose the right connection

| What you have | Profile | Controls |
| --- | --- | --- |
| Windows on a 128 GB NVIDIA RTX Spark N1X | [RTX Spark N1X](docs/spark-runtime.md) | Three model families, paired Decision, SSD offload, trials, GPU telemetry and gaming pause |
| A Windows PC with WSL 2 and a supported NVIDIA GPU | Windows + WSL 2 | Discover the cache, configure, start, stop and restart |
| Linux with NVIDIA Container Toolkit | Linux + Docker | Same managed controls on the local host |
| A DGX Spark or a Linux GPU server | Remote via SSH | Manage Docker on the remote host. Copy a tunnel command for other clients |
| A running vLLM server with a known URL | Existing vLLM API | Detect models, requests and KV cache. Link SSH, WSL or Linux for service control |
| A Mac with an external GPU server | SSH or API, optionally with SSH control | Control inference on the Linux host from macOS |

Windows, Linux and macOS are **client** platforms. The managed launcher targets NVIDIA GPUs on Linux. It uses Docker, a private loopback port and an explicit vLLM image. Compute compatibility depends on the selected GPU, driver, image and model. There is no bundled model or hosted inference subscription.

## First launch

1. Download your platform's package from [Releases](https://github.com/adrianweidig/eclipse-vllm/releases/latest) and check it against the published SHA-256 manifest. The Windows installer is per user. Initial releases have no third-party publisher signature or Apple notarization.
2. Select **Find connections with AI** or choose a connection manually. With SSH, first verify the host key independently and make sure your SSH alias works without an interactive password prompt.
3. For an existing service, enter the URL and choose **Service control**. Pick a Docker container or a systemd unit using **Find vLLM services**. Verify that the service actually belongs to that API. Save and check the profile.
4. For a new instance, choose **Model & memory**. Enter a public Hugging Face model ID or choose a model found in the cache. Review the memory budget and context before selecting **Start model**. Initial downloads can be large.
5. Add more profiles and use **Services** to check them together. Changing the selected profile never starts or stops a model by itself.

![Eclipse connection setup](assets/setup.png)

## Existing services

<p align="center"><img src="assets/bar.png" alt="Eclipse compact bar showing a remote model, queue and GPU load"></p>

An inference endpoint cannot bring itself back up once the server process has stopped. Eclipse keeps service control independent of the API, so the start button works even when the API is offline. External services keep their existing launch settings. Eclipse does not recreate or delete them.

- **Docker** supports named, persistent containers using official vLLM or NVIDIA vLLM images. Auto-removed containers are excluded.
- **systemd** supports system and user services with a direct vLLM executable or the supported Python entry point. The current account must already have permission to control the unit. No automatic sudo.
- **API only** is an explicit choice when you have no host permissions. Select **Link service** later to add power controls. If Eclipse detects an external server on a managed port, the same button opens a separate profile with the host prefilled.

![Linking an API to a service over SSH](assets/link-service.png)

![Eclipse service list](assets/services.png)

Screenshots show the actual interface with synthetic data from the [standard](tests/ui_smoke.py) and [N1X](tests/spark_ui.py) interface tests. The numbers are illustrative.

## Add connections with Codex or Claude Code

On first launch or under **+ → Find connections with AI**, describe the machine in your own words. For example, “Connect my DGX Spark using the SSH alias spark-lab and find its vLLM service.” You can also start with an empty description. The interactive CLI works out the connection type with you. Review up to eight proposed profiles, then choose **Add**. Existing profiles, session keys and the active connection stay in place. Importing profiles never starts a model.

| Describe the goal | Review the proposed hosts and services |
| --- | --- |
| ![Assisted vLLM setup](assets/assisted.png) | ![Connection review using demonstration data](assets/proposals.png) |

### Prepare an individual host

Choose **Codex** or **Claude Code** in the Windows installer or under **Setup assistant**. Install the vendor's official CLI separately. Check its login, sign in through its own terminal if necessary, review the generated brief and explicitly open the interactive session. You can also copy the brief to your preferred assistant.

The CLI may use a subscription or a separate billing method depending on your account. Eclipse does not provide an AI subscription, read OAuth tokens or run an unattended admin agent. The assistant can prepare Docker, GPU access and vLLM with your approval. Afterward, use **Save & check** in Eclipse to verify the result.

## Signed app updates

**Upgrading from 0.1 or 0.2?** Install [the latest package](https://github.com/adrianweidig/eclipse-vllm/releases/latest) once. Version 0.3 introduces background updates. Windows, macOS and Linux AppImage clients can apply a verified release on the next launch. Debian packages require a separate installation approval. Use **Updates** to check immediately, receive notifications only or switch to manual checks.

Eclipse updates the desktop app. Saved profiles, display preferences, model files and running services stay in place. API keys held only in memory expire when the app exits. See [update verification and recovery](docs/updates.md).

**Optional on Windows.** With a managed installation of SkyUse, open **Updates → SkyUse** to check, install or switch its automatic updates on or off. Eclipse follows SkyUse’s own preference even when Eclipse updates are manual. It checks about every 15 minutes while running, including in the tray. SkyUse verifies the release and installs between sessions. No Eclipse release or restart is required.

<details><summary>See update settings</summary>

![Automatic, notification-only and manual choices](assets/updates.png)

![Independent updates for an installed SkyUse client, with example data](assets/skyuse-updates.png)

</details>

## What stays local

Eclipse persists profile settings and display preferences in your user account. A selected decision service publishes short-lived local connection metadata without keys. Hardware readings, trial questions and responses stay out of the profile file. API keys entered in the password field are session-only. SSH uses your existing OpenSSH configuration. Standard hosts run [a short Python helper](src-tauri/host.py) over standard input on request. The standalone N1X profile stores its helper, weights and private credentials under the WSL user's home. No permanent Eclipse daemon is installed.

Read [the trust boundaries](SECURITY.md) before connecting a machine. In particular, keep the vLLM port private and use a tunnel or secure reverse proxy. [vLLM's security guidance](https://docs.vllm.ai/en/stable/usage/security/) explains the limits of API-key protection.

## Project

[Setup and troubleshooting](docs/setup.md) · [Architecture](docs/architecture.md) · [Contributing](CONTRIBUTING.md) · [Changelog](CHANGELOG.md) · [License](LICENSE)

MIT licensed. Free to use, modify, redistribute and use commercially with the license notice. Models, container images, dependencies and external services retain their own licenses and terms. Eclipse is an independent project. It is not affiliated with the Eclipse Foundation, the vLLM project, NVIDIA, OpenAI or Anthropic.
