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

**Windows installer** asks about WSL, SSH or an existing API and an optional CLI. The selections prefill the first run when launching from the final installer page. Silent installation never opens an agent session. Existing profiles take precedence. All desktop builds expose the same choices in the app, where supported by the OS.

**SSH** uses the system OpenSSH client and a host name or a simple alias. Set user, port, identity and jump host in your trusted SSH config. Verify the server fingerprint with the administrator first. Confirm the login works without an interactive prompt. Eclipse enables batch mode and strict host-key checking, and disables agent and X11 forwarding. It does not collect SSH passwords. An encrypted key can be loaded in your local SSH agent.

**Find hosts** reads simple Host aliases from your local SSH config or installed WSL distributions. Include directives and wildcard patterns are not expanded in the suggestion list. A configured alias can still be entered manually.

**API** accepts an origin such as `https://inference.example.org` or `http://127.0.0.1:8000/v1`. Network HTTP, embedded credentials, query strings, redirects and arbitrary paths are rejected. Keep the vLLM server behind a trusted gateway or a tunnel. If the gateway hides `/version` or changes both vLLM ownership and metrics labels, detection may fail. For a key-protected API enter the token in the password field each time the app starts. Use the API profile for authenticated monitoring. The SSH and WSL helper never receives that key.

To make a private service available to other desktop clients, use **Copy SSH tunnel** on an SSH profile. Review the command, choose a free local port, and run it in your terminal. Stop the tunnel with Ctrl+C. The remote service stays bound to loopback. A typical command is

```sh
ssh -N -o StrictHostKeyChecking=yes -o ExitOnForwardFailure=yes -o ForwardAgent=no -L 127.0.0.1:8000:127.0.0.1:8000 -- spark-lab
```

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

Eclipse passes a setup brief in an isolated working folder. The brief includes the chosen host alias, service or model and serving limits. It omits passwords, API keys, raw remote output and the profile display name. Check it before opening the CLI. You can copy it for another assistant. Provider tools may access other information subject to their own configuration. Deny unexpected changes. Return to Eclipse and verify the host and models after setup.

## Local data and removal

Settings use the application configuration directory for `io.github.adrianweidig.eclipse-vllm`, under the roaming application data folder on Windows, Application Support on macOS, or the XDG config directory on Linux. It contains `profiles.json`, a lock file and any setup briefs under `assistant/`. Treat it as private. Removing a profile never deletes weights. Closing or uninstalling the app leaves remote services running. Stop any managed containers first if you no longer need them. Remove the app and then, if desired, its own configuration directory.
