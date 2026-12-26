"""One-shot helper, sent on stdin to python3 -I - on a selected Linux host.

No daemon, shell expansion, SSH key access or local copy on the server. The
desktop has already checked the requested profile. This side also constrains
the container identity and its arguments before invoking the Docker CLI.
"""

import json
import math
import os
import platform
import re
import shutil
import subprocess
import urllib.error
import urllib.request
from pathlib import Path

OWNER = "io.github.adrianweidig.eclipse-vllm"
ATOM = r"[A-Za-z0-9][A-Za-z0-9._-]{0,95}"
IMAGE = r"(?:vllm/vllm-openai|nvcr\.io/nvidia/vllm)(?::v?[0-9][a-zA-Z0-9_.-]{0,95}|@sha256:[a-f0-9]{64})"


class Failure(Exception):
    pass


def run(argv, timeout=6):
    try:
        # Keep Docker on this machine. Do not follow an ambient remote context.
        env = {
            k: v
            for k, v in os.environ.items()
            if k not in ("DOCKER_HOST", "DOCKER_CONTEXT", "DOCKER_TLS_VERIFY", "DOCKER_CERT_PATH")
        }
        p = subprocess.run(
            argv,
            stdin=subprocess.DEVNULL,
            capture_output=True,
            timeout=timeout,
            env=env,
            check=False,
        )
        return p.returncode, p.stdout[:65536].decode("utf-8", "replace").strip()
    except (OSError, subprocess.TimeoutExpired):
        return 125, ""


def docker(*args, timeout=6):
    return run(["docker", "--context", "default", *args], timeout)


def container_name(p):
    ident = p["id"]
    if not re.fullmatch(r"[a-f0-9]{8}(?:-[a-f0-9]{4}){3}-[a-f0-9]{12}", ident):
        raise Failure("invalid")
    return "eclipse-vllm-" + ident


def owned(p):
    template = '{{.Id}} {{.State.Status}} {{index .Config.Labels "' + OWNER + '"}}'
    status, line = docker("container", "inspect", "--format", template, container_name(p))
    if status:
        return None, "absent"
    parts = line.split()
    if len(parts) != 3 or parts[-1] != p["id"] or not re.fullmatch("[a-f0-9]{64}", parts[0]):
        return None, "foreign"
    return parts[0], parts[1]


def hub():
    # Mount only the model cache, never ~/.cache/huggingface (which can hold a token).
    return Path.home() / ".cache" / "huggingface" / "hub"


def inventory():
    root = hub()
    models = []
    if not root.is_dir() or root.resolve() != root:
        return models
    for folder in root.glob("models--*"):
        if folder.is_symlink():
            continue
        model = folder.name[len("models--") :].replace("--", "/")
        if re.fullmatch(ATOM + "/" + ATOM, model) and any(folder.glob("snapshots/*/config.json")):
            models.append(model)
            if len(models) >= 128:
                break
    return sorted(models, key=str.casefold)


def launch_args(p):
    if (
        not re.fullmatch(ATOM + "/" + ATOM, p["model"])
        or ".." in p["model"]
        or not re.fullmatch(IMAGE, p["image"])
        or ".." in p["image"]
        or p["kv"] not in ("auto", "fp8", "fp8_e4m3", "fp8_e5m2")
    ):
        raise Failure("invalid")
    for key, lo, hi in (
        ("port", 1024, 65535),
        ("gpu", 10, 98),
        ("parallel", 1, 512),
        ("context", 512, 4194304),
        ("offload", 0, 512),
    ):
        if type(p[key]) is not int or not lo <= p[key] <= hi:
            raise Failure("invalid")
    cache = hub()
    if (
        cache.resolve() != cache
        or "," in str(cache)
        or "\n" in str(cache)
        or not cache.is_absolute()
    ):
        raise Failure("cache")
    return [
        "run",
        "--detach",
        "--pull=missing",
        "--name",
        container_name(p),
        "--label",
        OWNER + "=" + p["id"],
        "--security-opt=no-new-privileges",
        "--cap-drop=ALL",
        "--gpus",
        "all",
        "--shm-size=4g",
        "--publish",
        "127.0.0.1:" + str(p["port"]) + ":8000",
        "--mount",
        "type=bind,src=" + str(cache) + ",dst=/models/hub",
        "--env",
        "HF_HUB_CACHE=/models/hub",
        "--entrypoint",
        "vllm",
        p["image"],
        "serve",
        p["model"],
        "--host",
        "0.0.0.0",
        "--port",
        "8000",
        "--max-model-len",
        str(p["context"]),
        "--max-num-seqs",
        str(p["parallel"]),
        "--gpu-memory-utilization",
        f"{p['gpu'] / 100:.2f}",
        "--kv-cache-dtype",
        p["kv"],
        "--cpu-offload-gb",
        str(p["offload"]),
    ]


def change(p, action):
    if not shutil.which("docker") or docker("info", "--format", "{{.ServerVersion}}")[0]:
        raise Failure("docker")
    cid, phase = owned(p)
    if action == "restart":
        if not cid or phase != "running":
            raise Failure("not_owned")
        if docker("restart", "--time", "30", cid, timeout=70)[0]:
            raise Failure("restart")
        return {"result": "restarting"}
    if action == "stop":
        if not cid or phase not in ("running", "restarting", "paused"):
            raise Failure("not_owned")
        if docker("stop", "--time", "30", cid, timeout=42)[0]:
            raise Failure("stop")
        return {"result": "stopped"}
    if action != "start":
        raise Failure("invalid")
    args = launch_args(p)
    if phase == "foreign":
        raise Failure("not_owned")
    if phase == "running":
        raise Failure("running")
    if cid and (phase not in ("created", "exited", "dead") or docker("rm", cid)[0]):
        raise Failure("busy")
    hub().mkdir(parents=True, exist_ok=True)
    if docker(*args, timeout=1800)[0]:
        raise Failure("start")
    return {"result": "starting"}


class NoRedirect(urllib.request.HTTPRedirectHandler):
    def redirect_request(self, *args, **kwargs):
        return None


def read_api(port, path, limit=524288):
    opener = urllib.request.build_opener(urllib.request.ProxyHandler({}), NoRedirect())
    try:
        with opener.open(f"http://127.0.0.1:{port}{path}", timeout=3) as r:
            return r.status, r.read(limit).decode("utf-8", "replace")
    except urllib.error.HTTPError as error:
        return error.code, ""
    except (OSError, ValueError):
        return 0, ""


def metrics(data):
    fields = {
        "vllm:num_requests_running": "active",
        "vllm:num_requests_waiting": "waiting",
        "vllm:kv_cache_usage_perc": "cache",
        "vllm:gpu_cache_usage_perc": "cache",
    }
    result = {}
    for line in data.splitlines():
        key = fields.get(line.split("{", 1)[0].split(" ", 1)[0])
        if not key:
            continue
        try:
            value = float(line.rsplit(None, 1)[1])
            if math.isfinite(value) and 0 <= value <= 1e9:
                result[key] = (
                    max(result.get(key, 0), value) if key == "cache" else result.get(key, 0) + value
                )
        except (ValueError, IndexError):
            pass
    return result


def gpu_load():
    code, line = run(
        ["nvidia-smi", "--query-gpu=utilization.gpu", "--format=csv,noheader,nounits"], 3
    )
    values = [int(x) for x in line.splitlines() if x.isdigit() and len(x) <= 3 and int(x) <= 100]
    return max(values) if not code and values else None


def probe(p, full):
    port = p["port"]
    if type(port) is not int or not 1024 <= port <= 65535:
        raise Failure("invalid")
    _, phase = owned(p)
    reply = {"container": phase, "gpu": gpu_load(), "models": [], "state": "offline"}
    if full:
        reply.update(
            cached=inventory(),
            arch=platform.machine(),
            docker=not docker("info", "--format", "{{.ServerVersion}}")[0],
        )
    status, data = read_api(port, "/version", 8192)
    if not status:
        return reply
    if status != 200:
        reply["state"] = "auth" if status in (401, 403) else "unsupported"
        return reply
    version = json.loads(data).get("version")
    if not isinstance(version, str) or not re.fullmatch(r"[0-9][a-zA-Z0-9.+_-]{0,95}", version):
        raise Failure("unsupported")
    status, data = read_api(port, "/v1/models")
    if status != 200:
        reply["state"] = "auth" if status in (401, 403) else "offline"
        return reply
    models = json.loads(data).get("data", [])
    _, report = read_api(port, "/metrics", 1048576)
    if not (any(m.get("owned_by") == "vllm" for m in models) or "vllm:" in report):
        reply["state"] = "unsupported"
        return reply
    reply.update(state="ready", version=version, **metrics(report))
    reply["models"] = [
        m["id"] for m in models[:128] if isinstance(m.get("id"), str) and len(m["id"]) <= 192
    ]
    return reply


def service_name(name):
    return (
        isinstance(name, str)
        and bool(re.fullmatch(r"[a-zA-Z0-9][a-zA-Z0-9_.-]{0,127}", name))
        and ".." not in name
    )


def vllm_image(image):
    """Only attach to a known vLLM image family. Unknown wrappers are skipped."""
    return bool(
        re.fullmatch(
            r"(?:(?:docker\.io/)?vllm/(?:vllm-openai|vllm)|nvcr\.io/nvidia/vllm)"
            r"(?::[A-Za-z0-9_.-]+)?(?:@sha256:[a-f0-9]{64})?",
            image,
        )
    )


def systemctl(scope, *args, timeout=8):
    if scope not in ("system", "user"):
        raise Failure("invalid")
    return run(["systemctl", "--" + scope, "--no-pager", "--no-ask-password", *args], timeout)


def unit_info(scope, name):
    if not service_name(name) or not name.endswith(".service"):
        raise Failure("service")
    code, fields = systemctl(scope, "show", "--property=Id,ActiveState,LoadState,ExecStart", name)
    data = dict(line.split("=", 1) for line in fields.splitlines() if "=" in line)
    if code or data.get("Id") != name or data.get("LoadState") != "loaded":
        raise Failure("service")
    # Inspect the executable on the host. Never return the command line.
    command = data.get("ExecStart", "")
    direct = re.search(r"\bpath=/[^; ]*/vllm\s*;", command)
    module = re.search(r"\bpath=/[^; ]*/python[.0-9]*\s*;", command) and re.search(
        r"\bargv\[\]=\S+\s+-m\s+vllm\.entrypoints\.openai\.api_server(?:\s|;)", command
    )
    if not (direct or module):
        raise Failure("service")
    return {"active": "running", "inactive": "exited", "failed": "exited"}.get(
        data.get("ActiveState"), "transition"
    )


def container_info(name):
    if not service_name(name):
        raise Failure("service")
    code, line = docker(
        "container",
        "inspect",
        "--format",
        # Spark and the decision manager each own their workers. Do not
        # expose another power switch through the generic Docker inventory.
        '{{.Id}} {{.Name}} {{.Config.Image}} {{.State.Status}} {{.HostConfig.AutoRemove}}'
        '{{with .Config.Labels}}{{if or (index . "io.github.adrianweidig.eclipse-vllm.spark") '
        '(index . "io.github.adrianweidig.eclipse-vllm.decision") '
        '(index . "local.asus-qwen4.owner")}} paired{{end}}{{end}}',
        name,
    )
    parts = line.split()
    if (
        code
        or len(parts) != 5
        or parts[4] != "false"
        or parts[1] != "/" + name
        or not vllm_image(parts[2])
        or not re.fullmatch("[a-f0-9]{64}", parts[0])
    ):
        raise Failure("service")
    return parts[0], parts[3]


def services(scope):
    if scope == "docker":
        code, rows = docker("ps", "--all", "--format", "{{.Names}}")
        if code:
            raise Failure("docker")
        candidates = rows.splitlines()
    else:
        code, rows = systemctl(scope, "list-unit-files", "--type=service", "--no-legend", "--plain")
        if code:
            raise Failure("permission")
        candidates = [
            s.split()[0] for s in rows.splitlines() if s.split() and "vllm" in s.split()[0].lower()
        ]
    found = []
    for name in candidates[:64]:
        try:
            phase = container_info(name)[1] if scope == "docker" else unit_info(scope, name)
            found.append({"name": name, "phase": phase})
        except Failure:
            continue
    return {"services": found}


def existing(p, action):
    scope, name = p["serviceType"], p["service"]
    if scope not in ("docker", "system", "user"):
        raise Failure("invalid")
    if action == "list":
        return services(scope)
    if scope == "docker":
        cid, phase = container_info(name)
    else:
        phase = unit_info(scope, name)
    if action in ("probe", "discover"):
        return {"container": phase, "gpu": gpu_load()}
    if action not in ("start", "stop", "restart"):
        raise Failure("invalid")
    if (action == "start" and phase not in ("exited", "created", "dead")) or (
        action in ("stop", "restart") and phase not in ("running", "restarting")
    ):
        raise Failure("busy")
    if scope == "docker":
        # Use the verified immutable ID, never a reusable name. No rm or run here.
        options = [] if action == "start" else ["--time", "30"]
        code, _ = docker(action, *options, cid, timeout=75)
    else:
        code, _ = systemctl(scope, "--no-block", action, name, timeout=15)
    if code:
        raise Failure("permission")
    return {"result": action}


def main(raw):
    try:
        data = json.loads(bytes.fromhex(raw))
        action, profile = data["action"], data["profile"]
        if profile["kind"] == "endpoint":
            if not profile.get("controller"):
                raise Failure("invalid")
            result = existing(profile, action)
        elif action in ("probe", "discover"):
            result = probe(profile, action == "discover")
        else:
            result = change(profile, action)
    except Failure as error:
        result = {"error": str(error)}
    except (OSError, ValueError, TypeError, KeyError, AttributeError, IndexError, RuntimeError):
        result = {"error": "protocol"}
    print(json.dumps(result, ensure_ascii=True, allow_nan=False))
