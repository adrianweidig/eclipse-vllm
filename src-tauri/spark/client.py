"""Bounded local checks and trials. The caller first validates the Docker binding."""

import http.client
import json
import math
import time
from contextlib import contextmanager

from . import Failure
from .decision_service import (
    CHECKPOINT,
    MAX_INPUT_TOKENS,
    MAX_REQUEST_BYTES,
    REVISION,
    validated_request,
)
from .recipes import DECISION, QWEN

LIMIT = 1024**2


@contextmanager
def request(port, path, key, body=None, timeout=1.5):
    # HTTPConnection does not consult proxy variables or follow redirects.
    connection = http.client.HTTPConnection("127.0.0.1", port, timeout=timeout)
    headers = {"Authorization": "Bearer " + key}
    data = None
    if body is not None:
        data = json.dumps(body, ensure_ascii=False, allow_nan=False).encode()
        if len(data) > MAX_REQUEST_BYTES:
            raise Failure("spark_trial")
        headers["Content-Type"] = "application/json"
    try:
        connection.request("POST" if body is not None else "GET", path, data, headers)
        with connection.getresponse() as response:
            if response.status != 200:
                raise Failure("spark_key" if response.status in (401, 403) else "spark_offline")
            yield response
    except (http.client.HTTPException, OSError, ValueError, TypeError, KeyError, IndexError) as exc:
        raise Failure("spark_offline") from exc
    finally:
        connection.close()


def health(port, key, model, context):
    path = "/health" if model == DECISION else "/v1/models"
    try:
        with request(port, path, key) as response:
            payload = json.loads(response.read(LIMIT))
    except Failure as exc:
        if str(exc) == "spark_key":
            raise
        return "starting"
    if model == DECISION:
        if (
            payload.get("model") == model
            and payload.get("checkpoint") == CHECKPOINT
            and payload.get("revision") == REVISION
            and payload.get("precision") == "nvfp4"
            and payload.get("max_input_tokens") == MAX_INPUT_TOKENS
            and payload.get("state") in ("ready", "starting")
        ):
            return payload["state"]
    elif any(
        item.get("id") == model and item.get("max_model_len") == context
        for item in payload.get("data", [])
    ):
        return "ready"
    return "failed"


def metrics(port, key):
    names = {
        "vllm:num_requests_running": "active",
        "vllm:num_requests_waiting": "queued",
        "vllm:kv_cache_usage_perc": "cache_usage",
        "vllm:gpu_cache_usage_perc": "cache_usage",
    }
    result = {}
    try:
        with request(port, "/metrics", key) as response:
            lines = response.read(2 * LIMIT).decode("utf-8", "replace").splitlines()
    except Failure:
        return result
    for line in lines:
        field = names.get(line.split("{", 1)[0].split(" ", 1)[0])
        if not field:
            continue
        try:
            value = float(line.rsplit(None, 1)[1])
            if math.isfinite(value) and 0 <= value <= 1e9:
                if field == "cache_usage":
                    result[field] = max(result.get(field, 0), min(1.0, value))
                else:
                    result[field] = result.get(field, 0) + int(value)
        except (ValueError, IndexError):
            continue
    return result


def elapsed(start):
    return round((time.perf_counter() - start) * 1000, 3)


def chat_stream(response, start):
    """Time to first visible content excludes role, metadata and reasoning deltas."""
    text, ttft = [], None
    remaining = 8 * LIMIT
    while remaining > 0:
        line = response.readline(min(remaining, LIMIT))
        if not line:
            break
        remaining -= len(line)
        if not line.startswith(b"data:"):
            continue
        data = line[5:].strip()
        if data == b"[DONE]":
            if ttft is None:
                raise Failure("spark_trial")
            return {"text": "".join(text), "ttft_ms": ttft, "elapsed_ms": elapsed(start)}
        event = json.loads(data)
        if event.get("error"):
            raise Failure("spark_trial")
        for choice in event.get("choices", []):
            value = choice.get("delta", {}).get("content")
            if isinstance(value, str) and value:
                if ttft is None and value.strip():
                    ttft = elapsed(start)
                text.append(value)
    raise Failure("spark_trial")


def trial(port, key, model, settings, data):
    if not isinstance(data, dict):
        raise Failure("invalid")
    question, context = data.get("question"), data.get("context", "")
    kind = data.get("kind")
    if model == DECISION:
        body = {
            "type": kind,
            "question": question,
            "context": context,
            "options": data.get("options"),
        }
        try:
            validated_request(body)
        except ValueError as exc:
            raise Failure("invalid") from exc
        start = time.perf_counter()
        with request(port, "/v1/decide", key, body, 60) as response:
            result = json.loads(response.read(LIMIT))
            result["elapsed_ms"] = elapsed(start)
            return result

    tokens = data.get("max_tokens", 512)
    if (
        kind != "chat"
        or not isinstance(question, str)
        or not question.strip()
        or not isinstance(context, str)
        or type(tokens) is not int
        or not 1 <= tokens <= 8192
    ):
        raise Failure("invalid")
    content = (context + "\n\n" if context else "") + question
    body = {
        "model": model,
        "messages": [{"role": "user", "content": content}],
        "stream": True,
        "max_tokens": tokens,
    }
    # Keep a short diagnostic from spending its entire output budget on reasoning.
    effort = settings["reasoning_effort"]
    body["reasoning_effort"] = "none" if model == QWEN and effort == "auto" else effort
    start = time.perf_counter()
    with request(port, "/v1/chat/completions", key, body, 180) as response:
        return chat_stream(response, start)
