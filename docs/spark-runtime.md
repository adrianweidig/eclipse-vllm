# RTX Spark N1X on Windows

Eclipse has an optional profile for a 128 GB RTX Spark N1X laptop. The standalone runtime runs vLLM in ARM64 Linux containers inside WSL 2. It needs no separate Windows model supervisor. If you already have a compatible local supervisor, select that integration to keep using its existing models, keys and services. The standalone runtime has a separate cache.

## Before the first download

Choose **RTX Spark N1X** in the Windows installer or under **+** in Eclipse. If the device is detected, the installer suggests it. Choosing a profile never changes firmware memory settings. The desktop uses one window. Click a model's name to edit its profile or use its action button to start or test it.

![Connection choices in Eclipse with synthetic installation data](../assets/spark-connection.png)

**Use existing controller** is intended for installations that already have a compatible ASUS-Qwen4 supervisor under the current Windows user's Local AppData. Eclipse checks the installation and the loopback listener. It calls that controller for model changes and reads the current state at runtime. The optional one-time import copies position, display, pinning, transparency, compact mode, hidden items and login visibility. Credentials, prompts and service configuration stay with the original installation. Retire the earlier bar's login shortcut when migrating. Keep the supervisor running. The web chat button opens that installation's local UI.

**Set up in WSL 2** is the independent route for a fresh machine. It uses no existing supervisor files or private web frontend. Quick tests and local API access are built in. Before preparing models, check the following requirements.

- Use an ARM64 WSL 2 distribution with Python 3.10 or newer at `/usr/bin/python3`. Select a regular Linux user with a private home on the Linux filesystem.
- Make sure `docker --context default info` works from that account without elevation. The local Docker engine must support NVIDIA GPUs, Linux bind mounts and ARM64 images. Docker access is powerful. Only use a trusted installation.
- Check free space on **both** the Windows disk hosting the WSL distribution and the Linux filesystem. Leave room for Docker layers, temporary unpacking and compiled kernels in addition to the model estimates below.
- Keep host ports **8000** and **8002** available. Stop the service already using either port before choosing a conflicting profile. Eclipse will not take over a foreign container.

## Choose a model

| Model | Context and controls | Approximate weight download |
| --- | --- | ---: |
| [Qwen 4 NVFP4, RadixArk checkpoint](https://huggingface.co/RadixArk/Qwen4-35B-A3B-NVFP4/tree/b5e5f103d0413640b83981af5b9cb932fd0e6d53) | 8K–256K or 1M, vision, video, tools, FP8 KV cache, speculative decoding, optional SSD embeddings | 50 GB |
| [Mistral 5 Nano MXFP4 preview](https://huggingface.co/mistralai/NemoChonk-Nano-95B-A7B-Preview/tree/001e8a39c5a0559a4da5683056bcc5547f0a2a18) | 8K–1M, vision or text only, tools, MTP or eager mode, optional SSD embeddings | 65 GB |
| [NVIDIA Nemotron Decision NVFP4](https://huggingface.co/nvidia/NVIDIA-Nemotron-3.5-Decision-8B-NVFP4/tree/0fd7092f83574b762c23aef162fe79b1c651b368) | 8,192 input tokens, choice, binary probability and scoring. Run alone or alongside either chat model | 8 GB |

**Prepare** explicitly downloads the selected weights and the pinned [vLLM image](https://hub.docker.com/r/vllm/vllm-openai). Selecting a companion also prepares Decision. Both Qwen presets share their weights. Mistral and Decision share a container image. Opening Eclipse, checking status and starting a prepared service never fetch model weights or pull images. Canceling a transfer leaves partial shards available for the next preparation. A server may require a partial transfer to restart.

The runtime downloads public files from Hugging Face without using a saved Hub token. It checks revision metadata and file digests, then records file identities for fast offline checks. If files change, prepare the model again. A gated or unavailable revision will fail explicitly. Review each publisher's terms before downloading. The [Eclipse license](../LICENSE) covers the application. Weights, processors, container images and their dependencies retain their respective licenses.

**Qwen processor code.** The [checkpoint's tokenizer](https://huggingface.co/RadixArk/Qwen4-35B-A3B-NVFP4/blob/b5e5f103d0413640b83981af5b9cb932fd0e6d53/README-tokenizer.md) and vision processor require custom Python. The Qwen preparation prompt discloses this. Eclipse downloads only three executable files from the pinned revision, `tokenization_qwen4.py`, `encoding_qwen4.py` and `processing_qwen4.py`. Their [sizes and SHA-256 digests](../src-tauri/spark/assets.py) are part of the application. Eclipse verifies them on download and again before launch. The Qwen recipe enables `--trust-remote-code` for that local read-only directory with Hugging Face offline mode enabled. These flags limit Hub downloads. They do not block container networking. Only proceed if you trust this code, the image and your Docker host. The Mistral, Decision and generic managed launches leave remote code disabled.

## Decision selection

Both N1X decision models share **Decisions**. NVIDIA can work alongside chat. The Clef System One recipe adds image input on port `8101` and requires an existing image and model cache. Clients follow a single active entry. See [local decision models](decision-models.md) for the selection, stop, authorization and memory rules.

## Operate the profile

![Qwen at one million tokens with SSD embedding offload](../assets/spark-qwen.png)

**Save** remembers settings. The reasoning level applies immediately to Eclipse trials. Other clients can specify `reasoning_effort` per request. **Start** applies changes to the GPU configuration, replacing the current model if necessary. Starting the same running configuration again leaves it loaded.

During a paired start, the chat worker first establishes its GPU budget. Decision then starts and runs a fixed readiness check. **Stop** unloads both workers and cancels any pending companion start. **Gaming** unloads the workers temporarily. Returning to normal resumes the previous workload only if it was on and has not been manually stopped.

For everyday work, try the compact Qwen preset or Mistral at 256K before allocating 1M. The context includes the prompt, generated tokens, tool history and visual tokens. The maximum parallel request count shares a single KV pool. It does not guarantee that each request can fill its context simultaneously.

The runtime derives its allocation from the CUDA memory budget. Dedicated and shared Windows GPU segments use the same physical memory. Leave headroom for the desktop and other applications. Qwen's SSD option uses vLLM's disk-backed embedding table. Mistral's option reads individual input embedding rows from the pinned checkpoint, saves approximately 1.5 GiB and requires eager execution. Both modes can increase latency. Decision keeps its weights on the GPU.

## Connect a local client

![Local Decision test for two alternatives](../assets/spark-decision.png)

Use **Copy API key** to supply the bearer credential to a trusted local client. The standalone chat and NVIDIA pair uses one randomly generated key. Clef has a separate loopback-only service without a bearer token. The paired endpoints require an `Authorization: Bearer …` header. Keep the ports private. A bearer token alone is insufficient protection for a public vLLM service.

| Role | Address | Identifier |
| --- | --- | --- |
| OpenAI-compatible chat | `http://127.0.0.1:8000/v1` | `qwen4` or `mistral-5-nano` |
| Structured Decision | `POST http://127.0.0.1:8002/v1/decide` | `nemotron-decision` |

Decision takes a JSON object with `context`, `question`, `options` and `type`. For example, an authenticated client can send the following body.

```json
{
  "context": "The pickup is on Tuesday.",
  "question": "When is the pickup?",
  "options": ["Monday", "Tuesday"],
  "type": "choice"
}
```

The other types are `noul` for exactly two alternatives ordered false then true, and `score` for an ordered rating scale. Decision returns a chosen option and probabilities. For chat trials, time to first token measures the first visible text, excluding reasoning and stream metadata. Total time ends with the stream's completion event. For a Qwen trial with automatic reasoning, the existing supervisor path uses low effort and the standalone path switches reasoning off for that request. Neither changes the saved setting.

## Operations and troubleshooting

The embedded [host package](../src-tauri/spark) uses the Python standard library. vLLM, CUDA and model-specific Python dependencies run inside the pinned containers. [Recipes](../src-tauri/spark/recipes.py) list the exact image digests, checkpoint revisions and accepted settings. The helper uses the local default Docker context, publishes only to IPv4 loopback, runs the model process under the regular Linux UID and mounts weights and helper files read-only. The process receives its API key from a read-only file. No startup daemon is added.

On Windows, Eclipse creates `%APPDATA%\io.github.adrianweidig.eclipse-vllm\profiles.json` on save. It stores connection details and display preferences. The app reads available monitors and GPU counters on demand. Treat this folder as private. Closing the app leaves model processes running. To release their memory, use **Stop N1X models**.

| Windows shortcut | Behavior |
| --- | --- |
| `eclipse-vllm.exe --bar` | Open the saved profile as a compact bar. Return an open settings window to the bar. |
| `eclipse-vllm.exe --profiles` | Open the model settings in the same instance. |
| `eclipse-vllm.exe --bar --startup` | Use the bar at sign-in and honor **Hide at login**. |
| `eclipse-vllm.exe --tray` | Start hidden once without changing preferences. |

Quiet launches leave an already running instance alone. If the tray is unavailable, the window stays accessible. The N1X compact setting reduces both the width and height of the bar.

WSL stores app data under `~/.local/share/eclipse-vllm/`. The `runtime/` directory holds the versioned helper, `models/` holds revision-specific weights, and `profiles/<id>/` contains settings, the private `api.key` and compiled caches. Keep this directory private. Docker manages its own layers. Stopping a model preserves downloaded files.

If a launch fails, check the selected distribution, Docker GPU support, available memory and ports, then retry with a shorter context. Keep the pinned images together with their corresponding adapters. The Mistral loader and Decision protocol depend on specific vLLM internals. A changed image can require a new adapter. The [offline tests](../tests/test_spark_host.py) cover the control flow and integrity checks using simulated services. Actual capacity and compatibility depend on your Windows driver, WSL installation, Docker engine and GPU memory reservation.

## What was tested for 0.2.0

| Path | Observed coverage |
| --- | --- |
| Windows ARM64 on an ASUS ProArt P16 with RTX Spark N1X and 128 GB | Hardware detection, separate GPU segments, profile import, live status and native short requests to an already loaded Qwen 4 NVFP4 and Decision NVFP4 pair. |
| Independent WSL 2 path on ARM64 | Temporary private runtime, Docker discovery, ownership checks and status alongside existing services. Both pinned images accepted the generated launch arguments in offline parser checks with a simulated CUDA platform. |
| Qwen processor | A CPU-only check loaded the pinned tokenizer and image processor with a synthetic image. The library warned about the model configuration class. Text and image processing both completed. |
| Desktop controls | English and German UI checks with simulated model responses. Screenshots in this guide use example values. |

The independent path has not completed a fresh, full-weight CUDA launch of each model on a clean machine. The checks above do not establish throughput, capacity at maximum context or time to answer a million-token prompt.
