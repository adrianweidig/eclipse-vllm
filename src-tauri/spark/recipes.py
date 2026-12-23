"""Reviewed ARM64 images and the complete N1X tuning surface. No custom CLI."""

import json
import math

from . import Failure
from .decision_service import CHECKPOINT, MAX_INPUT_TOKENS, REVISION
from .decision_service import MODEL as DECISION

QWEN = "qwen4"
MISTRAL = "mistral-5-nano"
QWEN_VARIANTS = ("nvfp4-256k", "nvfp4")
CHAT_WINDOWS = (262144, 8192, 32768, 65536, 131072, 1048576)
QWEN_EFFORTS = ("auto", "none", "low", "high", "xhigh")
FP4_DECISION_GIB = 8.5

QWEN_IMAGE = (
    "vllm/vllm-openai@sha256:d835af2c76ac370346ada7d8e8e61152fbf0a401b03f7732be3039fb49951d67"
)
NANO_IMAGE = (
    "vllm/vllm-openai@sha256:1c205a259e2e86e5ae4eea22f918d3de24b9cd60fccf8f59bd1ceb0b6b3943fa"
)
IMAGES = {QWEN: QWEN_IMAGE, MISTRAL: NANO_IMAGE, DECISION: NANO_IMAGE}
SOURCES = {
    QWEN: ("RadixArk/Qwen4-35B-A3B-NVFP4", "b5e5f103d0413640b83981af5b9cb932fd0e6d53"),
    MISTRAL: (
        "mistralai/NemoChonk-Nano-95B-A7B-Preview",
        "001e8a39c5a0559a4da5683056bcc5547f0a2a18",
    ),
    DECISION: (CHECKPOINT, REVISION),
}
# Approximate decimal GB, excluding Docker layers and compiled kernels.
DOWNLOAD_GB = {QWEN: 50, MISTRAL: 65, DECISION: 8}

# The first item of each allowed range is the default. No free-form CLI flags.
RANGES = {
    "nvfp4-256k": {
        "context_window": CHAT_WINDOWS[:-1],
        "reasoning_effort": QWEN_EFFORTS,
        "ssd_offload": (False, True),
        "max_num_seqs": (16, 8, 4, 1),
        "mtp": (3, 2, 1, 0),
        "with_decision": (False, True),
    },
    "nvfp4": {
        "context_window": (1048576,),
        "reasoning_effort": QWEN_EFFORTS,
        "ssd_offload": (False, True),
        "max_num_seqs": (16, 8, 4, 1),
        "mtp": (1, 0),
        "with_decision": (False, True),
    },
    MISTRAL: {
        "context_window": CHAT_WINDOWS,
        "reasoning_effort": ("low", "high", "max"),
        "ssd_offload": (False, True),
        "vision": (True, False),
        "acceleration": ("mtp3", "eager"),
        "max_num_seqs": (0, 1, 2, 4, 8),
        "with_decision": (False, True),
    },
    # Only the NVFP4 checkpoint is provisioned.
    DECISION: {"precision": ("nvfp4",), "ssd_offload": (False,)},
}


def validate(variant, settings):
    if not isinstance(variant, str) or variant not in RANGES or not isinstance(settings, dict):
        raise Failure("invalid")
    ranges = RANGES[variant]
    for key, value in settings.items():
        choices = ranges.get(key)
        if not choices or type(value) is not type(choices[0]) or value not in choices:
            raise Failure("invalid")
    return {key: settings.get(key, choices[0]) for key, choices in ranges.items()}


def model(variant):
    return QWEN if variant in QWEN_VARIANTS else variant


def components(variant, settings):
    return [model(variant)] + ([DECISION] if settings.get("with_decision") else [])


def mistral_sequences(settings):
    if settings.get("max_num_seqs"):
        return settings["max_num_seqs"]
    return 2 if settings["context_window"] == 1048576 or settings["acceleration"] == "eager" else 4


def cache_per_request_gib(variant, settings):
    # One fully used context. Actual sparse allocation varies with request length.
    return settings["context_window"] * (8.07 / 1194211 if variant == MISTRAL else 18.5 / 1625904)


def gpu_budget_gib(variant, settings):
    """Local engine allocation including its cache, before the desktop and other apps."""
    settings = validate(variant, settings)
    long = settings.get("context_window") == 1048576
    disk = settings["ssd_offload"]
    if variant == DECISION:
        return FP4_DECISION_GIB
    kv = cache_per_request_gib(variant, settings)
    if variant == MISTRAL:
        # Keep room for long individual reads. The short profiles do not reserve
        # a million-token cache for a handful of 8K or 32K contexts.
        budget = (69 if long else 68) if settings["acceleration"] == "mtp3" else 72
        if settings["with_decision"]:
            budget = min(69 if long else 67, budget)
        if settings["context_window"] < 262144:
            budget = min(budget, math.ceil(62 + 1.1 * kv * mistral_sequences(settings)))
        return budget - (1.5 if disk else 0) - (0 if settings["vision"] else 3)
    limit = {"nvfp4-256k": 42, "nvfp4": 48}[variant] if disk else 65
    if settings["context_window"] < 262144:
        base = 32 if disk else 51
        return min(limit, math.ceil(base + 1.1 * kv * settings["max_num_seqs"]))
    return limit


def fraction(variant, settings, cuda_gib):
    """Match the target allocation across Windows dedicated/shared memory splits."""
    if variant == DECISION:
        return "0.12"
    return f"{math.floor(10000 * gpu_budget_gib(variant, settings) / cuda_gib) / 10000:.4f}"


def flags(variant, options, cuda_gib):
    settings = validate(variant, options)
    args = [
        "serve",
        "/model",
        "--served-model-name",
        model(variant),
        "--host",
        "0.0.0.0",
        "--port",
        "8000",  # Inside the Docker bridge only.
        "--allowed-origins",
        "[]",
        "--gpu-memory-utilization",
        fraction(variant, settings, cuda_gib),
    ]
    if variant == DECISION:
        length = str(MAX_INPUT_TOKENS + 1)
        return args + [
            "--middleware",
            "decision_vllm.Decisions",
            "--max-model-len",
            length,
            "--max-num-batched-tokens",
            length,
            "--max-num-seqs",
            "8",
            "--enforce-eager",
            "--no-enable-prefix-caching",
        ]

    nano = variant == MISTRAL
    parser = "mistral" if nano else "qwen4"
    effort = settings["reasoning_effort"]
    defaults = {"reasoning_effort": "xhigh" if effort == "auto" else effort}
    if not nano:
        defaults["preserve_thinking"] = True
    args += [
        "--middleware",
        "codex_tools.CodexTools",
        "--enable-prefix-caching",
        "--enable-prompt-tokens-details",
        "--max-model-len",
        str(settings["context_window"]),
        "--max-num-seqs",
        str(mistral_sequences(settings) if nano else settings["max_num_seqs"]),
        "--enable-auto-tool-choice",
        "--tool-call-parser",
        parser,
        "--reasoning-parser",
        parser,
        "--default-chat-template-kwargs",
        json.dumps(defaults),
    ]

    if nano:
        fast = settings["acceleration"] == "mtp3"
        args += [
            "--tokenizer-mode",
            "mistral",
            "--config-format",
            "mistral",
            "--load-format",
            "mistral",
            "--max-num-batched-tokens",
            "2048" if fast else "1024",
            "--override-generation-config",
            '{"temperature":1.0,"top_p":1.0,"min_p":0.005}',
        ]
        if fast:
            args += ["--speculative-config", '{"method":"mtp","num_speculative_tokens":3}']
        if not fast or settings["ssd_offload"]:
            args.append("--enforce-eager")
        if not settings["vision"]:
            args.append("--language-model-only")
        return args

    # Qwen's AutoTokenizer and AutoProcessor use a fixed local implementation.
    # assets.prepared verifies all three modules before the worker can launch.
    engram = (
        {"disk_offload": True}
        if settings["ssd_offload"]
        else {"cpu_offload": False, "disk_offload": False, "dp_shared_memory": False}
    )
    args += [
        "--trust-remote-code",
        "--engram-config",
        json.dumps(engram),
        "--cpu-offload-gb",
        "0",
        "--offload-group-size",
        "0",
        "--max-num-batched-tokens",
        "8192" if variant == "nvfp4-256k" else "2048",
        "--kv-cache-dtype",
        "fp8",
        "--attention-config.indexer_kv_dtype",
        "fp8",
        "--media-io-kwargs",
        '{"video":{"num_frames":-1}}',
        "--override-generation-config",
        '{"temperature":1.0,"top_p":0.95,"top_k":20}',
    ]
    if settings["mtp"]:
        spec = {
            "method": "mtp",
            "num_speculative_tokens": settings["mtp"],
            "index_share_for_mtp_iteration": True,
        }
        args += ["--speculative-config", json.dumps(spec)]
    return args
