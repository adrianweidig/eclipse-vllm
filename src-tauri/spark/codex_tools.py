"""Codex tool types for vLLM's built-in OpenAI server. No transport or scheduler."""

import hmac
import json
import os
from pathlib import Path


def codex_catalog(window, slug="qwen4"):
    nano = slug == "mistral-5-nano"
    name = "Mistral 5 Nano" if nano else "Qwen4"
    levels = (
        (("low", "Low"), ("high", "High"))
        if nano
        else (("none", "Off"), ("low", "Low"), ("high", "High"), ("xhigh", "Very high"))
    )
    return {
        "models": [
            {
                "slug": slug,
                "display_name": name + " (Eclipse, local)",
                "description": "Eclipse vLLM",
                "visibility": "list",
                "priority": 0,
                "supported_in_api": True,
                "base_instructions": "",
                "shell_type": "shell_command",
                "apply_patch_tool_type": "freeform",
                "support_verbosity": False,
                "supports_search_tool": True,
                "input_modalities": ["text"]
                if nano and os.environ.get("ECLIPSE_VISION") != "1"
                else ["text", "image"],
                "supported_reasoning_levels": [{"effort": e, "description": d} for e, d in levels],
                "default_reasoning_level": "low",
                "context_window": window,
                "truncation_policy": {"mode": "tokens", "limit": 10000},
                "experimental_supported_tools": [],
            }
        ]
    }


def adapt_tools(body):
    search = False
    for tool in body.get("tools") or ():
        kind, fmt = tool.get("type"), tool.get("format") or {}
        if kind == "custom" and fmt.get("type") == "grammar":
            # Qwen accepts the same free-form input. Codex still validates the patch.
            tool["format"] = {"type": "text"}
            tool["description"] = (tool.get("description") or "") + "\n" + fmt.get("definition", "")
        elif kind == "tool_search" and tool.get("execution") == "client":
            tool.pop("execution")
            tool.update(type="function", name="tool_search")
            search = True
    if search and isinstance(body.get("input"), list):
        history = []
        for item in body["input"]:
            if item.get("type") == "tool_search_call":
                history.append(
                    {
                        "type": "function_call",
                        "name": "tool_search",
                        "call_id": item["call_id"],
                        "arguments": json.dumps(item["arguments"], ensure_ascii=False),
                    }
                )
            elif item.get("type") == "tool_search_output":
                found = item.get("tools", [])
                # vLLM merges and deduplicates additional_tools, including namespaces.
                names = [
                    entry["name"] + "__" + sub["name"] if "tools" in entry else sub["name"]
                    for entry in found
                    for sub in entry.get("tools", [entry])
                ]
                history.append(
                    {
                        "type": "function_call_output",
                        "call_id": item["call_id"],
                        "output": json.dumps(names),
                    }
                )
                history.append({"type": "additional_tools", "role": "developer", "tools": found})
            else:
                history.append(item)
        body["input"] = history
    return search


def search_event(raw, ids):
    # The pinned vLLM router yields one full SSE event per ASGI body frame.
    if not raw.startswith(
        (
            b"event: response.output_item.",
            b"event: response.function_call_arguments.",
            b"event: response.completed",
            b"event: response.incomplete",
        )
    ):
        return raw
    if not ids and b"tool_search" not in raw:
        return raw
    header, _, data = raw.partition(b"\ndata: ")
    event = json.loads(data)
    if event.get("item_id") in ids:
        return None
    changed = False
    for item in [event["item"]] if "item" in event else event.get("response", {}).get("output", []):
        if (
            item.get("type") == "function_call"
            and item.get("name") == "tool_search"
            and not item.get("namespace")
        ):
            ids.add(item["id"])
            args = item.get("arguments") or "{}"
            try:
                arguments = json.loads(args)
            except ValueError:
                arguments = {"query": args}
            search = {
                "type": "tool_search_call",
                "execution": "client",
                "id": item["id"],
                "call_id": item["call_id"],
                "status": item["status"],
                "arguments": arguments,
            }
            item.clear()
            item.update(search)
            changed = True
    return header + b"\ndata: " + encode(event) + b"\n\n" if changed else raw


def encode(value):
    return json.dumps(value, ensure_ascii=False, separators=(",", ":")).encode()


class CodexTools:
    def __init__(self, app):
        self.app = app
        token = Path("/run/secrets/eclipse_api_key").read_bytes().strip()
        if not token:
            raise RuntimeError("Missing chat credential")
        self.auth = b"Bearer " + token

    async def __call__(self, scope, receive, send):
        if scope["type"] == "websocket":
            return await send({"type": "websocket.close", "code": 1008})
        if scope["type"] != "http":
            return await self.app(scope, receive, send)
        # Guard metrics and the adapter itself, including non-/v1 paths.
        if not hmac.compare_digest(dict(scope["headers"]).get(b"authorization", b""), self.auth):
            from starlette.responses import Response

            return await Response(status_code=401)(scope, receive, send)
        catalog = (
            scope["path"] == "/v1/models"
            and scope["method"] == "GET"
            and b"client_version=" in scope["query_string"]
        )
        if not catalog:
            if (
                scope["path"] != "/v1/responses"
                or scope["method"] != "POST"
                or (b"x-codex-tools", b"1") not in scope["headers"]
            ):
                return await self.app(scope, receive, send)
            raw = bytearray()
            while True:
                part = await receive()
                if part["type"] == "http.disconnect":
                    return
                raw.extend(part.get("body", b""))
                if len(raw) > 64 * 1024**2:
                    from starlette.responses import Response

                    return await Response(status_code=413)(scope, receive, send)
                if not part.get("more_body"):
                    break
            try:
                body = json.loads(raw)
                search = adapt_tools(body) and body.get("stream")
                raw = encode(body)
                del body
            except (ValueError, KeyError, TypeError, AttributeError):
                search = False  # Delegate malformed requests to vLLM's validator.
            headers = [(k, v) for k, v in scope["headers"] if k != b"content-length"]
            scope = {**scope, "headers": [*headers, (b"content-length", str(len(raw)).encode())]}
            original = receive

            async def receive():
                nonlocal raw
                if raw is None:
                    return await original()
                data, raw = raw, None
                return {"type": "http.request", "body": bytes(data)}

            if not search:
                return await self.app(scope, receive, send)

        ids = set()
        success = False

        async def emit(message):
            nonlocal success
            if message["type"] == "http.response.start":
                success = message["status"] == 200
                if catalog and success:
                    message["headers"] = [
                        (k, v) for k, v in message["headers"] if k != b"content-length"
                    ]
            elif success and message.get("body"):
                if catalog:
                    result = json.loads(message["body"])
                    for model in result.get("data", []):
                        if model["id"] in ("qwen4", "mistral-5-nano"):
                            result.update(codex_catalog(model["max_model_len"], model["id"]))
                    message["body"] = encode(result)
                else:
                    data = search_event(message["body"], ids)
                    if data is None:
                        return
                    message["body"] = data
            await send(message)

        await self.app(scope, receive, emit)
