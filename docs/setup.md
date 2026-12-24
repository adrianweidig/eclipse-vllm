# Setup guide

## Choose a host

Eclipse has two independent paths. The API reports what a server is serving. A controller can start or stop a particular service on its host. You can point both at the same system or use an HTTPS gateway in front of a private machine.

| Profile | Desktop requirement | Host requirement |
| --- | --- | --- |
| [RTX Spark N1X](spark-runtime.md) | Windows ARM64 on the 128 GB variant | Compatible Windows supervisor or ARM64 WSL 2 with local Docker, Python 3.10+ and NVIDIA GPU access |
| WSL 2 | Windows with wsl.exe | Linux distribution with /usr/bin/python3, Docker's default context, NVIDIA GPU access |
| Linux | Linux desktop | Same requirements on the local Linux machine |
| SSH | OpenSSH client on the desktop | Linux with /usr/bin/python3, key-based SSH and the selected service manager |
| Existing vLLM API | A routable HTTPS origin or loopback URL | vLLM exposing /version and /v1/models. Optional /metrics. Attach a controller for power actions |

For managed model launches, use a current Linux distribution with Python 3.9 or newer, a supported NVIDIA driver, Docker and GPU integration. The app does not install drivers or change host security policy. Review the [NVIDIA Container Toolkit guide](https://docs.nvidia.com/datacenter/cloud-native/container-toolkit/latest/install-guide.html) and [vLLM Docker instructions](https://docs.vllm.ai/en/stable/deployment/docker/). The [DGX Spark playbook](https://build.nvidia.com/spark/vllm/instructions) provides device-specific guidance. On Windows, follow [CUDA on WSL](https://docs.nvidia.com/cuda/wsl-user-guide/index.html).

A multi-architecture image can still lack the correct GPU kernels. Check the exact model and device combination. macOS is a client for remote inference. CPU-only, Apple Silicon GPU, AMD GPU and non-vLLM inference engines are outside the managed launcher's scope.

## First connection

On an N1X laptop, the installer suggests **RTX Spark N1X**. Use **+** in Eclipse to add it alongside existing connections. A profile stores one backend choice. The existing Windows supervisor reads its own models and credentials. A fresh WSL installation uses a private cache and requires a separate preparation step. See [the full guide](spark-runtime.md) for the differences and disk requirements.

**Windows installer** offers AI-assisted setup, RTX Spark N1X, WSL, SSH or an existing API and an optional CLI. The selections prefill the first run when launching from the final installer page. Silent installation never opens an agent session. Existing profiles take precedence. All desktop builds expose the same choices in the app, where supported by the OS.

**SSH** uses the system OpenSSH client and a host name or a simple alias. Set user, port, identity and jump host in your trusted SSH config. Verify the server fingerprint with the administrator first. Confirm the login works without an interactive prompt. Eclipse enables batch mode and strict host-key checking, and disables agent and X11 forwarding. It does not collect SSH passwords. An encrypted key can be loaded in your local SSH agent.

**Find hosts** reads simple Host aliases from your local SSH config or installed WSL distributions. Include directives and wildcard patterns are not expanded in the suggestion list. A configured alias can still be entered manually.

**API** accepts an origin such as `https://inference.example.org` or `http://127.0.0.1:8000/v1`. Network HTTP, embedded credentials, query strings, redirects and arbitrary paths are rejected. Keep the vLLM server behind a trusted gateway or a tunnel. If the gateway hides `/version` or changes both vLLM ownership and metrics labels, detection may fail. For a key-protected API enter the token in the password field each time the app starts. Use the API profile for authenticated monitoring. The SSH and WSL helper never receives that key.

To make a private service available to other desktop clients, use **Copy SSH tunnel** on an SSH profile. Review the command, choose a free local port, and run it in your terminal. Stop the tunnel with Ctrl+C. The remote service stays bound to loopback. A typical command is

```sh
ssh -N -o StrictHostKeyChecking=yes -o ExitOnForwardFailure=yes -o ForwardAgent=no -L 127.0.0.1:8000:127.0.0.1:8000 -- spark-lab
```

## Choose a model card

1. Select **Models → Connect model**. Choose a connection type or use the assistant. Each generic connection gets one card. The N1X profile has dedicated controls for its built-in model families.
2. Select the card. Choose a reported ID, type a specific ID or follow the first model in the server's model list. **Other ID** means the server is available but the selected ID was absent. **Unchecked** means there is no recent status sample. A fixed ID and a short label only affect display. Service controls apply to the entire service, including its other models.
3. Assign the role or keep automatic grouping. A role is a display preference. It does not configure a client such as SkyUse, change the server's inference protocol or establish support for images.
4. Pin the card to check that connection across profiles. The active profile stays visible. Eclipse checks additional pinned connections approximately every 30 seconds while the bar is visible. A compact N1X bar shows up to two extra cards and a regular connection shows up to three. The count opens the rest. **Check all** contacts all configured hosts on demand.
5. Right-click the bar or press **Shift+F10** to choose visible items, transparency, compact mode, display, centering and always on top. Open **Control bar** to fine-tune the percentage. Drag the logo to reposition the bar.

## Optional SkyUse model matching

The Windows app can show a locally installed SkyUse profile. Standard vLLM connections work without SkyUse, an ASUS supervisor or a specific model family.

1. In **Models → Connect model**, add the local API and choose its exact served model ID. Use the same numeric loopback address and port as the configured SkyUse service. Eclipse accepts the API URL with or without a trailing `/v1`. A fixed selection avoids ambiguity on multi-model servers.
2. With a matching local motion profile, the existing card shows **SkyUse motion**. The compatible ASUS supervisor has its own check for the original NVIDIA Decision binding. A different checkpoint or an unrelated server with the same model name does not inherit that association.
3. If SkyUse explicitly shares a local System One service for images and motion, the configured model ID, API origin and protocol must match. **Vision + text** denotes images and structured motion descriptions. A matching API card retains its own controls and offers a **SkyUse** shortcut. The bar shows a single item when that card is visible.
4. **Ready** depends on a successful service check. A configuration alone cannot change it. The optional integration never sends a motion request, loads weights or switches a client. To change the service used by SkyUse, use SkyUse itself.

## Start and stop existing services

Choose **Existing vLLM API → Service control**, select the transport, then select **Docker**, **systemd · system** or **systemd · user**. Enter the host and use **Find vLLM services**. The account needs permission for the operation. A successful status check alone does not grant permission to start or stop a service.

**Example with two services.** An administrator runs two persistent containers on `spark-lab`, one for chat and one for scoring. Create one profile per container. Set the private API address for each, select SSH and Docker, then select the matching container by name. If the APIs use SSH tunnels, use a different local port for each tunnel. The Services view can stop the chat container while scoring stays online. Select **API only** explicitly when you only have a monitoring account.

Docker discovery recognizes persistent named containers in the official vLLM image families, in the default Docker context. A matching image name is a compatibility check, not a signature check. Only link trusted services. Eclipse checks the container again and uses its ID for the action. It cannot restart a container removed by another tool. Containers using auto-removal are excluded. Use a single control plane if another supervisor would immediately recreate a stopped service.

Systemd discovery filters unit file names containing `vllm` and verifies the direct executable. Enter a different simple name such as `inference.service` manually. Direct `vllm` and `python -m vllm.entrypoints.openai.api_server` are recognized. Shell wrappers, arbitrary commands and template instances are outside this first version. Systemd actions are queued without an interactive privilege prompt. Refresh to see the new state.

The app cannot prove that a gateway points to the unit you selected. Verify the host, service name and URL displayed in the confirmation. The **Services** page checks configured profiles in pairs on request. Only the active profile is polled in the overview and compact bar.

## Launch a new model

![Standard vLLM model dashboard](../assets/dashboard.png)

Choose a Linux, WSL or SSH profile for a Docker-managed instance. Save and check the connection, then select **Model & memory**.

- Use a public Hugging Face ID in `organization/model` form. A small public checkpoint such as `Qwen/Qwen3-0.6B` is a useful first test. The app lists cache folders with a model config. A cache entry can still be incomplete.
- Weight quantization is chosen by the checkpoint. KV cache type is a separate setting. Support varies by hardware and model. Keep `auto` unless you know the image supports the requested cache precision.
- GPU budget is the vLLM memory utilization setting per instance. It cannot guarantee that a model fits or reserve resources for other applications. Lower the context or parallel sequence limit if the server fails to initialize.
- CPU offload uses host memory in GiB. Zero disables it. Model weights cached on disk are separate from runtime offload.
- The default image is the pinned multi-architecture manifest for vLLM 0.35.0. A versioned tag or SHA-256 digest from `vllm/vllm-openai` or `nvcr.io/nvidia/vllm` can be specified. Use trusted versions with `vllm serve` on PATH.
- On first launch Docker can pull an image and the server can download weights. The Docker bind mount exposes only the default Hugging Face hub cache, read/write. Keep the cache separate from sensitive files. Symlinked cache roots are rejected. Docker's default user can create root-owned cache files. Gated downloads requiring a token are not configured automatically.
- To switch a managed model, stop it, update and save the profile, then start. Stopped, Eclipse-owned containers can be recreated. The cached weights remain on disk. Restarting a running container preserves its existing launch settings.

The launch settings map to [vLLM serve arguments](https://docs.vllm.ai/en/stable/cli/serve/). A service can remain in startup for minutes before its API responds. On failure check the host's Docker logs locally. Do not post raw logs to public issues.

## Optional subscription-assisted setup

Install [Codex CLI](https://developers.openai.com/codex/cli/) or [Claude Code](https://code.claude.com/docs/en/setup) using the official instructions. Open Eclipse's **Setup assistant**, select the provider, use **Check CLI**, then **Sign in** if necessary. After login, check again. Choose the correct provider account in the official terminal. An authenticated CLI can still be configured for API billing. Check your selected plan before continuing.

### Identify one or more endpoints

1. Use **AI-assisted setup** in the Windows installer, **Find connections with AI** on the welcome screen, or the same button under **+**. You can also use **Find and add new connections** in the setup assistant. A CLI login check runs when this page opens.
2. Select the CLI. Describe the intended host in up to 500 characters, or start with an empty description. Avoid credentials, keys and private data. Confirm **Open terminal** and continue there. Explicitly approve any host checks and verify SSH host keys independently. The [assistant brief](../src-tauri/discovery.md) asks for targeted discovery and excludes network scans, model starts and changes to other workloads.
3. Eclipse checks for `ECLIPSE-RESULT.json` in this hand-off directory while the page is open. The CLI must write the documented result for a preview to appear. If the result is rejected, ask the CLI to correct the schema and use **Check now**. The first accepted result is frozen for review. Discard it and start again to change it.
4. Verify the proposed targets before clicking **Add**. One proposal can contain one to eight profiles. A library can contain 32 profiles, including at most one N1X profile. Entries matching an existing API origin, host and port, or N1X profile are skipped. To change an existing service, edit its connection directly.
5. The first new profile becomes active only when the library was empty. Eclipse checks the active profile using its usual transport. It never runs a model start from an import. Provide any API key in the connection settings. For a new host, complete the setup below, review the server limits and start the model separately.

**Privacy.** Connection discovery uses a fresh working folder and does not send the existing library to the CLI. CLI configuration, billing, tool permissions and retention are independent. Adding or discarding a proposal removes the known hand-off files on a best-effort basis. A crash, closing Eclipse mid-session or files created by the CLI can leave data under `assistant/`. Closing Eclipse does not terminate a separate terminal.

### Prepare a selected connection

Eclipse passes a setup brief in an isolated working folder. The brief includes the chosen host alias, service or model and serving limits. It omits passwords, API keys, raw remote output and the profile display name. Check it before opening the CLI. You can copy it for another assistant. Provider tools may access other information subject to their own configuration. Deny unexpected changes. Return to Eclipse and verify the host and models after setup.

## Local data and removal

Settings use the application configuration directory for `io.github.adrianweidig.eclipse-vllm`, under the roaming application data folder on Windows, Application Support on macOS, or the XDG config directory on Linux. It contains `profiles.json`, the separate [update preference](updates.md) in `updates.json` if configured, a lock file and any setup briefs under `assistant/`. Treat it as private. Removing a profile never deletes weights. Closing or uninstalling the app leaves remote services running. Stop any managed containers first if you no longer need them. Remove the app and then, if desired, its own configuration directory.
