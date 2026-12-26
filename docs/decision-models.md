# Decision models

The shared picker is available from Eclipse 0.5.0. Client software can be [updated independently](updates.md#skyuse-on-windows).

Eclipse selects a single decision service for local clients. A **decision model** ranks or selects from a set of options. A model can also accept images, structured motion descriptions or both. Chat remains a separate workload. Clients such as SkyUse can follow the same selection.

## Choose a service

1. Open **Decisions** in the sidebar or click the decision slot on the bar. Selecting a card shows its capabilities and connection details. It leaves the running service alone.
2. Select **Use** for a running model or **Start** for a managed service. Eclipse checks the exact model and its service. Only a verified selection becomes **Active · Ready**. Other services can show **Ready** without receiving new client requests through Eclipse.
3. To change the selection, review the switch prompt. An N1X service explicitly launched by the manager can be stopped. An existing service attached for use stays running. Changing the NVIDIA partner can reload a chat service and requires confirmation. Wait for outstanding requests to finish.
4. **Disconnect clients** withdraws the published connection and leaves the worker available. **Stop** operates on the managed service. With a plain API, **Disconnect** is the available action. To control a service through its host, configure [service control](setup.md#start-and-stop-existing-services). An action on a service affects all models it serves.

For the first connection on a machine with saved profiles, you can launch Eclipse once with `--bar --initial-decision=nemotron-decision`. Use `clef-flash` or the UUID of a saved decision profile for other targets. The primary instance checks the existing service with **Use**. It accepts no address or credentials on the command line and cannot start a model or change an existing selection. A previous disconnect, a second instance or `--startup` disables the option. Later launches verify the saved choice automatically.

The green status shows availability to compatible clients. Eclipse cannot tell which clients are currently connected. Manual client settings take precedence. A model switch can invalidate a session. Begin a new session to pick up a new binding.

![Decision model picker showing one active client connection. All values are illustrative.](../assets/decisions.png)

## Add your own vLLM model

1. Under **Models → Connect model**, save a local API such as `http://127.0.0.1:9411/v1` or a local WSL or Linux profile. The endpoint must be HTTP on numeric IPv4 loopback, port 1024 through 65535. A single trailing `/v1` is accepted in the profile. For a managed host the served ID must match its configured model. An N1X profile reserves 8002 and 8101 for its built-in decision entries.
2. Edit the card, choose a **fixed** model ID and set **Role → Decision model**. Select the protocol the server actually implements. **Display only** keeps a normal model card without sharing a connection. Enabling a role or input option does not install a server extension.
3. Enable **Image** for a System One model that accepts image input. Enable **Motion facts** if the service can use structured motion descriptions as text. Every shared model needs text choice. Declare **Client key** when the client must supply a bearer token. Save the card, open **Decisions** and explicitly select **Use** or **Start**.
4. Use **Refresh** to check the service. Remote API and SSH profiles keep their original controls. Only local endpoints are eligible for the shared file. Eclipse never sends trial data to verify a connection.

![Local System One profile with image and motion inputs enabled. All values are illustrative.](../assets/decision-settings.png)

## Optional N1X recipes

| Entry | Inputs | Protocol | Verification |
| --- | --- | --- | --- |
| NVIDIA Nemotron Decision NVFP4 | Text choices and motion facts | `POST /v1/decide` | `GET /health` must confirm the model, state and checkpoint. The N1X controller must confirm readiness. The ASUS adapter also checks the Windows listener and the engine key file. |
| Clef Flash BF16 | Text choices, images and motion facts | `POST /v1/systemone` | `GET /v1/models` must contain the exact ID advertised by vLLM. Starting and stopping a managed container also checks its label, ID and image. |

NVIDIA can run by itself or with a chat model. Clef handles both image and motion inputs in one service. It needs no NVIDIA companion. One selection occupies one bar slot. Right-click the bar to control its visibility independently of the running service.

Clef's Windows launcher uses WSL and the local Docker context. It requires the already cached vLLM image and complete model snapshot specified in [the launch recipe](../src-tauri/src/decision/clef.rs). Its volume is `eclipse-vllm-hf-cache`, with read-only reuse of a compatible legacy cache. The start check uses a temporary container without network or GPU access. A missing image or snapshot stops the operation before a switch. There is no automatic download for this recipe. An existing System One API can also be connected.

The managed recipe binds to `127.0.0.1:8101`, uses an 8,192-token window and permits up to 16 concurrent sequences. It requests 42% of the CUDA memory budget. The preflight requires that allocation plus 12 GiB free and a reported temperature below 80 °C. These are launch safeguards. Actual memory use and throughput depend on the host. A busy chat workload may leave too little headroom.

**Stop N1X models** and **Gaming** withdraw the corresponding client connection and stop a Clef worker owned by the manager. A separately managed service keeps its own lifecycle. Select a model again to share it after the pause. The client never starts a second decision service.

## After a service outage

From 0.5.1, Eclipse keeps a previously verified selection through a timeout, a temporary service failure or a restart. Clients see `off` as soon as the failure is detected. The bar shows **Reconnecting**. The background worker waits ten seconds between checks and continues in the tray. It can restore sharing after Eclipse reopens, even if the service is still starting. Recovery never loads, restarts or switches models.

The saved profile, model ID, address, protocol, capabilities and authorization reference must still match. Eclipse checks readiness again, including the protected N1X checks where applicable. A different model ID, a rejected key or a changed binding ends recovery. A key entered for this application session may need to be entered again after exit.

Use **Disconnect** while waiting to cancel recovery without changing the service. **Stop**, **Gaming**, removing the NVIDIA partner or an explicit off request reported by the controller also cancel the selection across launches. A plain API may simply disappear when stopped outside Eclipse. Use **Disconnect** in Eclipse to keep it unshared when it returns. If an earlier Eclipse version already forgot your selection, use **Use** once to select the running model again.

## Read-only client contract

Eclipse publishes `decision.json` in the Tauri app-local data directory. On Windows the path is `%LOCALAPPDATA%\io.github.adrianweidig.eclipse-vllm\decision.json`. Clients need read access only. The separate `decision-selection.json` under the application configuration directory is private manager state. Neither file contains a bearer token.

The file is UTF-8 JSON, at most 8 KiB, replaced atomically. The following example uses an illustrative timestamp. A real lease expires 45 seconds after a successful check and is refreshed periodically, including while the application is in the tray.

```json
{
  "schema": 1,
  "state": "ready",
  "url": "http://127.0.0.1:8101",
  "model": "Cloudflare/clef-flash",
  "protocol": "systemone",
  "capabilities": ["choice", "text", "image", "motion_facts"],
  "auth_ref": "none",
  "expires_at": 1800000045
}
```

An explicit disconnect, stop or application exit withdraws the binding. A failed health check withdraws an active binding. On restart a saved selection requires a new successful check. If the manager crashes, the last published record expires by itself.

```json
{"schema":1,"state":"off"}
```

### Consumer checks

- Accept only a regular local file, the exact schema and the allowed field set. Reject duplicates, invalid types, unsupported protocols, unknown capabilities, expired records and expiry times over 60 seconds into the future. Treat missing, invalid and off records as unavailable.
- Use only a numeric loopback URL of the form `http://127.0.0.1:PORT`. Construct the request path from the supported protocol. Disable redirects and proxies. Check the exact model ID and each required input. `decide` cannot accept `image`.
- Bind a session to the URL, model, protocol, capabilities and authorization reference. Check before use and before accepting results. An expiry renewal with the same identity can continue a session. If the binding changes, stop using it. Never silently reroute a request or auto-start a model.
- Treat the file as local discovery metadata. It grants no authorization. Protect the user account, file location and loopback listener. A same-user process can replace local files or impersonate a service.

### Authorization references

| Value | Client behavior |
| --- | --- |
| `none` | Send no credentials. |
| `asus-engine` | Only for `http://127.0.0.1:8002`, `nemotron-decision`, `decide` with the existing ASUS engine key. Verify checkpoint `nvidia/NVIDIA-Nemotron-3.5-Decision-8B-NVFP4`. The file cannot supply a key path. |
| `env:ECLIPSE_DECISION_API_KEY` | Client-side secret configured separately for a trusted, fixed URL, model and protocol. Used for keyed local APIs and the standalone NVIDIA recipe. |

For an environment-key connection in SkyUse, set `ECLIPSE_DECISION_API_KEY` in the client environment and bind `SKYUSE_TRUSTED_DECISION` to the exact tuple, for example `http://127.0.0.1:9411|lab/selector|systemone`. Never put the key in that tuple, a profile URL or the shared file. An API key entered in Eclipse lives in the current app session and is separate from the client's key.
