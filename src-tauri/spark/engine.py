"""Constrained Docker bridge for one ARM64 N1X profile. No remote contexts."""

import ctypes
import json
import os
import platform
import re
import socket
import subprocess
import time
from pathlib import Path

from . import Failure, assets, private, recipes, regular

LABEL = "io.github.adrianweidig.eclipse-vllm.spark"
ROLES = ("chat", "decision")


def user():
    if not hasattr(os, "getuid") or os.getuid() == 0:
        raise Failure("spark_path")
    return f"{os.getuid()}:{os.getgid()}"


def docker_env():
    return {
        k: v
        for k, v in os.environ.items()
        if k not in ("DOCKER_HOST", "DOCKER_CONTEXT", "DOCKER_TLS_VERIFY", "DOCKER_CERT_PATH")
    }


def docker(*args, timeout=8, allow_missing=False, error="docker"):
    try:
        process = subprocess.run(
            ["docker", "--context", "default", *args],
            env=docker_env(),
            timeout=timeout,
            stdin=subprocess.DEVNULL,
            capture_output=True,
            check=False,
        )
    except (OSError, subprocess.TimeoutExpired) as exc:
        raise Failure(error) from exc
    if process.returncode:
        if allow_missing and b"no such" in process.stderr.lower():
            return None
        raise Failure(error)
    return process.stdout.decode("utf-8").strip()


def installed(image):
    arch = docker(
        "image", "inspect", "--format", "{{.Os}}/{{.Architecture}}", image, allow_missing=True
    )
    return arch == "linux/arm64"


def pull(image, check_cancel):
    """Only explicit preparation can fetch or update a Docker image."""
    if installed(image):
        return
    command = ["docker", "--context", "default", "pull", "--platform", "linux/arm64", image]
    try:
        with subprocess.Popen(
            command,
            env=docker_env(),
            stdin=subprocess.DEVNULL,
            stdout=subprocess.DEVNULL,
            stderr=subprocess.DEVNULL,
        ) as process:
            deadline = time.monotonic() + 3 * 3600
            try:
                while process.poll() is None:
                    check_cancel()
                    if time.monotonic() >= deadline:
                        raise Failure("spark_timeout")
                    try:
                        process.wait(timeout=1)
                    except subprocess.TimeoutExpired:
                        pass
            finally:
                if process.poll() is None:
                    process.kill()
            if process.returncode or not installed(image):
                raise Failure("spark_image")
    except OSError as exc:
        raise Failure("docker") from exc


def cuda_gib(variant, settings):
    """Use CUDA's actual per-process budget. Never add WSL RAM to VRAM."""
    if platform.machine().lower() not in ("arm64", "aarch64"):
        raise Failure("spark_hardware")
    try:
        wsl = "/usr/lib/wsl/lib/libcuda.so.1"
        lib = ctypes.CDLL(wsl if Path(wsl).is_file() else "libcuda.so.1")
        device, context = ctypes.c_int(), ctypes.c_void_p()
        if lib.cuInit(0) or lib.cuDeviceGet(ctypes.byref(device), 0):
            raise Failure("spark_hardware")
        if lib.cuDevicePrimaryCtxRetain(ctypes.byref(context), device):
            raise Failure("spark_hardware")
        try:
            free, total = ctypes.c_size_t(), ctypes.c_size_t()
            if lib.cuCtxSetCurrent(context) or lib.cuMemGetInfo_v2(
                ctypes.byref(free), ctypes.byref(total)
            ):
                raise Failure("spark_hardware")
        finally:
            lib.cuDevicePrimaryCtxRelease_v2(device)
    except (OSError, AttributeError) as exc:
        raise Failure("spark_hardware") from exc

    gib = total.value / 1024**3
    target = recipes.gpu_budget_gib(variant, settings)
    if settings.get("with_decision"):
        target += max(recipes.FP4_DECISION_GIB, 0.12 * gib)
    if target > 0.90 * gib or gib < 72:
        raise Failure("spark_hardware")
    return gib


def available(port):
    with socket.socket() as test:
        test.setsockopt(socket.SOL_SOCKET, socket.SO_REUSEADDR, 1)
        try:
            test.bind(("127.0.0.1", port))
            test.listen(1)
        except OSError as exc:
            raise Failure("spark_port") from exc


def name(profile, role):
    return f"eclipse-spark-{profile}-{role}"


def inspect(profile, role):
    """Reject reused names, mismatched model images, or non-loopback mappings."""
    expected = name(profile, role)
    raw = docker("container", "inspect", expected, allow_missing=True)
    if raw is None:
        return None
    item = json.loads(raw)[0]
    config, host = item["Config"], item["HostConfig"]
    labels = config.get("Labels") or {}
    variant = labels.get(LABEL + ".variant")
    cid = item["Id"]
    if (
        item["Name"] != "/" + expected
        or labels.get(LABEL) != profile
        or labels.get(LABEL + ".role") != role
        or variant not in recipes.RANGES
        or (variant == recipes.DECISION) != (role == "decision")
        or config["Image"] != recipes.IMAGES[recipes.model(variant)]
        or not re.fullmatch("[a-f0-9]{64}", cid)
        or host.get("NetworkMode") not in ("bridge", "default")
        or host.get("Privileged")
    ):
        raise Failure("not_owned")
    try:
        port = int(labels[LABEL + ".port"])
        settings = recipes.validate(variant, json.loads(labels[LABEL + ".settings"]))
    except (KeyError, ValueError, Failure, TypeError) as exc:
        raise Failure("not_owned") from exc
    expected_map = {"8000/tcp": [{"HostIp": "127.0.0.1", "HostPort": str(port)}]}
    if not 1024 <= port <= 65535 or host.get("PortBindings") != expected_map:
        raise Failure("not_owned")
    return {
        "cid": cid,
        "running": item["State"]["Running"],
        "port": port,
        "variant": variant,
        "settings": settings,
        "parent": labels.get(LABEL + ".parent"),
    }


def remove(container):
    if not container:
        return
    # Mutations only ever use immutable IDs from the validated inspect result.
    if container["running"]:
        docker("stop", "--time", "30", container["cid"], timeout=45, error="spark_stop")
    docker("rm", container["cid"], timeout=15, error="spark_stop")


def mount(source, target, writable=False):
    if (
        not source.is_absolute()
        or source.resolve() != source
        or any(c in str(source) for c in ',"\r\n')
    ):
        raise Failure("spark_path")
    mode = "" if writable else ",readonly"
    return ["--mount", f"type=bind,source={source},target={target}{mode}"]


def command(root, profile, port, variant, settings, cuda, parent=None):
    """Only the compilation cache is writable and only a single profile key is exposed."""
    settings = recipes.validate(variant, settings)
    model = recipes.model(variant)
    role = "decision" if model == recipes.DECISION else "chat"
    labels = {
        LABEL: profile,
        LABEL + ".role": role,
        LABEL + ".variant": variant,
        LABEL + ".port": str(port),
        LABEL + ".settings": json.dumps(settings, sort_keys=True),
    }
    if parent:
        labels[LABEL + ".parent"] = parent
    args = [
        "run",
        "--detach",
        "--name",
        name(profile, role),
        "--restart=no",
        "--pull=never",
        "--user",
        user(),
        "--workdir",
        "/tmp",
        "--platform",
        "linux/arm64",
        "--network",
        "bridge",
        "--gpus",
        "all",
        "--publish",
        f"127.0.0.1:{port}:8000",
        "--security-opt=no-new-privileges",
        "--cap-drop=ALL",
        "--shm-size",
        "1g" if role == "decision" else "4g",
        "--log-driver",
        "local",
    ]
    for key, value in labels.items():
        args += ["--label", f"{key}={value}"]

    profile_dir = root / "profiles" / profile
    cache = private(profile_dir / "cache" / model)
    for subdir in ("cuda", "torchinductor", "triton"):
        private(cache / subdir)
    args += mount(assets.folder(root, model), "/model")
    args += mount(cache, "/tmp/.cache", writable=True)
    args += mount(profile_dir / "api.key", "/run/secrets/eclipse_api_key")
    modules = (
        ["serve", "decision_service", "decision_vllm"]
        if role == "decision"
        else ["serve", "codex_tools"]
    )
    if model == recipes.MISTRAL:
        modules.append("mistral_loader")
    for module in modules:
        path = Path(__file__).with_name(module + ".py")
        regular(path)
        args += mount(path, "/opt/eclipse/" + path.name)

    env = [
        "PYTHONPATH=/opt/eclipse",
        "PYTHONDONTWRITEBYTECODE=1",
        "HOME=/tmp",
        "USER=eclipse",
        "XDG_CACHE_HOME=/tmp/.cache",
        "HF_HOME=/tmp/.cache/huggingface",
        "TORCH_HOME=/tmp/.cache/torch",
        "VLLM_CACHE_ROOT=/tmp/.cache/vllm",
        "VLLM_CONFIG_ROOT=/tmp/.config/vllm",
        "CUDA_CACHE_PATH=/tmp/.cache/cuda",
        "TORCHINDUCTOR_CACHE_DIR=/tmp/.cache/torchinductor",
        "TRITON_CACHE_DIR=/tmp/.cache/triton",
        "HF_HUB_OFFLINE=1",
        "TRANSFORMERS_OFFLINE=1",
        "VLLM_NO_USAGE_STATS=1",
        "DO_NOT_TRACK=1",
        "VLLM_USE_RUST_FRONTEND=0",
    ]
    if model != recipes.QWEN:
        env.append("PYTORCH_ALLOC_CONF=expandable_segments:True")
    if model == recipes.MISTRAL:
        env += [
            "ECLIPSE_MISTRAL=1",
            f"ECLIPSE_VISION={int(settings['vision'])}",
            f"ECLIPSE_MISTRAL_SSD={int(settings['ssd_offload'])}",
        ]
    for value in env:
        args += ["--env", value]
    args += ["--entrypoint", "python3", recipes.IMAGES[model], "-B", "/opt/eclipse/serve.py"]
    return args + recipes.flags(variant, settings, cuda)


def launch(command):
    cid = docker(*command, timeout=75, error="spark_start")
    if not re.fullmatch("[0-9a-f]{64}", cid):
        raise Failure("spark_start")
    return cid
