"""Eclipse Decision protocol on vLLM's native NemotronForDecision service.

Both entry points run in the same event loop. Parallel client requests reach
the vLLM scheduler together, with no second web service or CPU model copy.
"""

import asyncio
import hmac
import json
import time

from decision_service import (  # Imported by name in the isolated vLLM container.
    CHECKPOINT,
    KEY_PATH,
    MAX_INPUT_TOKENS,
    MAX_REQUEST_BYTES,
    MODEL,
    REVISION,
    decision_payload,
    decision_result,
    validated_request,
)


class Decisions:
    def __init__(self, app):
        self.app = app
        token = KEY_PATH.read_bytes().strip()
        if not token:
            raise RuntimeError("Missing local Decision credential")
        self.auth = b"Bearer " + token
        self.running = self.completed = 0
        self.state = "starting"
        self.warmup_ms = 0
        self.warm = None

    @staticmethod
    async def predict(handler, payload):
        from vllm.entrypoints.generate.structured_decisions.protocol import (
            StructuredDecisionRequest,
        )

        request = StructuredDecisionRequest(model=MODEL, **payload)
        answer = await handler.create_decision(request)
        if getattr(answer, "error", None) is not None:
            raise ValueError("Invalid input or read exceeds length limit")
        if answer.model != MODEL or not answer.answers:
            raise RuntimeError("Unexpected decision model response")
        return answer.model_dump()

    async def warmup(self, handler):
        start = time.perf_counter()
        try:
            payload = decision_payload(
                "Der Termin ist am Mittwoch.",
                "An welchem Tag ist der Termin?",
                ["Montag", "Mittwoch"],
                "choice",
            )
            answer = await asyncio.wait_for(self.predict(handler, payload), 150)
            if answer["answers"]["decision"]["choice"] != "1":
                raise RuntimeError("Readout did not match test label")
            self.warmup_ms = round((time.perf_counter() - start) * 1000, 3)
            self.state = "ready"
            print(f"Eclipse NVFP4 verified. Decision warmup {self.warmup_ms} ms", flush=True)
        except Exception as error:  # noqa: BLE001 - mark any backend initialization failure unhealthy
            self.state = "failed"
            # Only the constant startup self-test is logged, never user requests.
            print("Eclipse NVFP4 warmup failed", type(error).__name__, flush=True)

    async def __call__(self, scope, receive, send):
        if scope["type"] == "websocket":
            return await send({"type": "websocket.close", "code": 1008})
        if scope["type"] == "lifespan":
            # Start the fixed calibration even when no desktop is polling health.
            async def on_start(message):
                if message["type"] == "lifespan.startup.complete" and self.warm is None:
                    state = getattr(scope.get("app"), "state", None)
                    handler = getattr(state, "serving_structured_decisions", None)
                    if handler is not None:
                        self.warm = asyncio.create_task(self.warmup(handler))
                await send(message)

            return await self.app(scope, receive, on_start)
        if scope["type"] != "http":
            return await self.app(scope, receive, send)
        from starlette.requests import Request
        from starlette.responses import JSONResponse

        async def reply(payload, status=200):
            res = JSONResponse(payload, status_code=status, headers={"Cache-Control": "no-store"})
            await res(scope, receive, send)

        if not hmac.compare_digest(dict(scope["headers"]).get(b"authorization", b""), self.auth):
            return await reply({"error": "Unauthorized"}, 401)
        path, method = scope["path"], scope["method"]
        if path in ("/v1/models", "/metrics") and method == "GET":
            return await self.app(scope, receive, send)
        handler = getattr(scope["app"].state, "serving_structured_decisions", None)
        if handler is not None and self.warm is None:
            self.warm = asyncio.create_task(self.warmup(handler))
        if path == "/health" and method == "GET":
            if handler is None:
                return await reply({"state": "failed", "detail": "Missing vLLM Decision protocol"})
            if handler.strategy.context.engine_client.errored:
                self.state = "failed"
            return await reply(
                {
                    "state": self.state,
                    "model": MODEL,
                    "checkpoint": CHECKPOINT,
                    "revision": REVISION,
                    "dtype": "nvfp4",
                    "precision": "nvfp4",
                    "ssd_offload": False,
                    "max_input_tokens": MAX_INPUT_TOKENS,
                    "warmup_ms": self.warmup_ms,
                    "running": self.running,
                    "waiting": 0,
                    "completed": self.completed,
                }
            )
        if method != "POST" or path not in ("/v1/decide", "/v1/systemone"):
            return await reply({"error": "Unknown endpoint"}, 404)
        if self.state != "ready" or handler is None:
            return await reply({"error": "Decision is not ready"}, 503)
        start = time.perf_counter()
        request = Request(scope, receive=receive)
        try:
            if not 0 < int(request.headers.get("content-length", "0")) <= MAX_REQUEST_BYTES:
                return await reply({"error": "Invalid request size"}, 413)
            data = await asyncio.wait_for(request.body(), 20)
            if len(data) > MAX_REQUEST_BYTES:
                return await reply({"error": "Invalid request size"}, 413)
            body = json.loads(data)
            if path == "/v1/decide":
                context, question, options, kind = validated_request(body)
                payload = decision_payload(context, question, options, kind)
            else:
                if not isinstance(body, dict) or set(body) - {
                    "state",
                    "questions",
                    "instructions",
                    "model",
                    "read_kwargs",
                }:
                    raise ValueError("Text or JSON only")
                if body.get("model", MODEL) != MODEL:
                    raise ValueError("Unknown model")
                payload = {key: value for key, value in body.items() if key != "model"}
            self.running += 1
            try:
                result = await self.predict(handler, payload)
                if path == "/v1/decide":
                    result = decision_result(result, options, kind, CHECKPOINT, start)
                self.completed += 1
            finally:
                self.running -= 1
        except (ValueError, KeyError, TypeError, RecursionError, TimeoutError):
            return await reply({"error": "Check decision request and token length"}, 400)
        except Exception:  # noqa: BLE001 - never return handler exceptions or prompts to clients
            return await reply({"error": "Local Decision inference failed"}, 503)
        return await reply(result)
