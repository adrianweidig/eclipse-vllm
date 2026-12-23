"""Shared request and response protocol for the native NVFP4 Decision service."""

import time
from pathlib import Path

MODEL = "nemotron-decision"
CHECKPOINT = "nvidia/NVIDIA-Nemotron-3.5-Decision-8B-NVFP4"
REVISION = "0fd7092f83574b762c23aef162fe79b1c651b368"
MAX_INPUT_TOKENS = 8192
MAX_OPTIONS = 256  # Number of choice and score labels in the pinned decision.json.
MAX_REQUEST_BYTES = 512 * 1024
KEY_PATH = Path("/run/secrets/eclipse_api_key")


def validated_request(payload):
    if not isinstance(payload, dict) or set(payload) - {"type"} != {
        "context",
        "question",
        "options",
    }:
        raise ValueError("Expected context, question and options")
    kind = payload.get("type", "choice")
    if kind not in ("choice", "noul", "score"):
        raise ValueError("Unknown decision type")
    context, question, options = (payload[field] for field in ("context", "question", "options"))
    if not isinstance(context, str) or not isinstance(question, str) or not question.strip():
        raise ValueError("Context and question must be text; question must be nonempty")
    if (
        not isinstance(options, list)
        or not 2 <= len(options) <= MAX_OPTIONS
        or (kind == "noul" and len(options) != 2)
    ):
        raise ValueError("Invalid option count")
    if any(not isinstance(option, str) or not option.strip() for option in options):
        raise ValueError("Options must be nonempty text")
    if len({item.strip() for item in options}) != len(options):
        raise ValueError("Options must be distinct")
    return context, question, options, kind


def decision_payload(context, question, options, kind):
    criteria = (
        options
        if kind == "score"
        else {"false": options[0], "true": options[1]}
        if kind == "noul"
        else {str(i): text for i, text in enumerate(options)}
    )
    return {
        "state": context,
        "questions": {"decision": {"type": kind, "instructions": question, "criteria": criteria}},
    }


def decision_result(result, options, kind, checkpoint, start):
    answer = result["answers"]["decision"]
    if kind == "noul":
        probabilities = [1.0 - answer["noul"], answer["noul"]]
        extra = {"probability_true": answer["noul"]}
    else:
        probabilities = [answer["probabilities"][str(i)] for i in range(len(options))]
        extra = {"confidence": answer["confidence"]}
        if kind == "score":
            extra["score"] = answer["score"]
    choice_index = max(range(len(options)), key=probabilities.__getitem__)
    return {
        "model": MODEL,
        "checkpoint": checkpoint,
        "type": kind,
        "choice": options[choice_index],
        "choice_index": choice_index,
        "probabilities": probabilities,
        **extra,
        "input_tokens": result["usage"]["input_tokens"],
        "duration_ms": round((time.perf_counter() - start) * 1000, 3),
    }
