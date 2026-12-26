"""N1X lifecycle, provisioning and adapters. No network, Docker, GPU or real home."""

import hashlib
import io
import json
import os
import sys
import tempfile
import time
import unittest
from contextlib import ExitStack, nullcontext
from pathlib import Path
from unittest.mock import AsyncMock, Mock, patch

sys.path.insert(0, str(Path(__file__).resolve().parents[1] / "src-tauri"))
from spark import (
    Failure,
    assets,
    client,
    codex_tools,
    decision_service,
    engine,
    main,
    recipes,
)
from spark.decision_service import decision_payload, validated_request

ID = "48dd475e-9ea1-4d28-9ff7-36b8b94cdfdf"
QWEN = "nvfp4-256k"
NANO = recipes.MISTRAL
DECISION = recipes.DECISION


class Docker:
    """Parse the real command and give inspect a Docker-shaped fixture."""

    def __init__(self):
        self.items, self.commands, self.removed = {}, [], []

    def __call__(self, *args, **kwargs):
        if args[:2] == ("image", "inspect"):
            return "linux/arm64"
        if args[:2] == ("container", "inspect"):
            entry = self.items.get(args[2])
            return json.dumps([entry]) if entry else None
        if args[0] == "run":
            self.commands.append(args)
            name = args[args.index("--name") + 1]
            labels = dict(args[i + 1].split("=", 1) for i, x in enumerate(args) if x == "--label")
            ip, port, dest = args[args.index("--publish") + 1].split(":")
            cid = f"{len(self.commands):064x}"
            self.items[name] = {
                "Id": cid,
                "Name": "/" + name,
                "State": {"Running": True},
                "Config": {"Image": args[args.index("--entrypoint") + 2], "Labels": labels},
                "HostConfig": {
                    "NetworkMode": args[args.index("--network") + 1],
                    "PortBindings": {dest + "/tcp": [{"HostIp": ip, "HostPort": port}]},
                },
            }
            return cid
        if args[0] in ("stop", "rm"):
            name, item = next((k, v) for k, v in self.items.items() if v["Id"] == args[-1])
            if args[0] == "stop":
                item["State"]["Running"] = False
            else:
                assert not item["State"]["Running"]
                self.removed.append(self.items.pop(name)["Id"])
            return ""
        raise AssertionError("Unexpected Docker command")


class Lifecycle(unittest.TestCase):
    def setUp(self):
        stack = ExitStack()
        self.addCleanup(stack.close)
        self.home = Path(stack.enter_context(tempfile.TemporaryDirectory())).resolve()
        self.docker = Docker()
        stack.enter_context(patch.object(Path, "home", return_value=self.home))
        stack.enter_context(patch.object(engine, "user", return_value="1000:1000"))
        stack.enter_context(patch.object(engine, "docker", side_effect=self.docker))
        stack.enter_context(patch.object(engine, "cuda_gib", return_value=98.5))
        stack.enter_context(patch.object(engine, "available"))
        self.available = stack.enter_context(patch.object(assets, "prepared", return_value=True))
        self.health = stack.enter_context(patch.object(client, "health", return_value="ready"))
        stack.enter_context(patch.object(client, "metrics", return_value={"queued": 2}))
        if os.name == "nt":
            stack.enter_context(patch.object(main, "exclusive", return_value=nullcontext()))

    def call(self, action, **kwargs):
        return main.run({"id": ID, "action": action, **kwargs})

    def test_strict_settings_and_ports(self):
        for bad in ({"id": "../../x"}, {"port": True}, {"port": 8002}, {"decisionPort": "9000"}):
            self.assertEqual(self.call("probe", **bad), {"error": "invalid"})
        for variant, options in [
            ("../nvfp4", {}),
            (QWEN, {"mtp": True}),
            (NANO, {"vision": 1}),
            (QWEN, {"context_window": 1048576}),
            (DECISION, {"precision": "bf16"}),
            (DECISION, {"ssd_offload": True}),
            (NANO, {"flags": ["--privileged"]}),
        ]:
            self.assertEqual(
                self.call("start", variant=variant, settings=options), {"error": "invalid"}
            )
        self.assertFalse(self.docker.commands)

    def test_quick_start_restore_idempotency_and_switch(self):
        self.assertTrue(self.call("info")["keep_display"])
        self.assertFalse(self.call("toggle-display")["keep_display"])
        self.call("save", variant=QWEN, settings={"context_window": 32768, "ssd_offload": True})
        self.assertFalse(self.docker.commands)
        first = self.call("start", variant=QWEN)
        self.assertEqual(first["context_window"], 32768)
        self.assertEqual(first["queued"], 2)
        self.assertFalse(first["keep_display"])
        self.call("start", variant=QWEN)
        self.call("save", variant=NANO, settings={"vision": False, "ssd_offload": True})
        self.assertEqual(len(self.docker.commands), 1)
        self.assertTrue(self.call("probe")["chat_ready"])
        nano = self.call("start", variant=NANO)
        self.assertEqual(nano["capabilities"], ["chat", "tools"])
        self.assertEqual(len(self.docker.removed), 1)
        self.assertIn("--language-model-only", self.docker.commands[-1])
        self.assertIn("--enforce-eager", self.docker.commands[-1])
        self.assertIn("ECLIPSE_MISTRAL_SSD=1", self.docker.commands[-1])
        self.assertEqual(self.call("gaming")["state"], "paused")
        self.assertTrue(self.call("normal")["ready"])
        self.call("gaming")
        self.call("stop")
        self.assertEqual(self.call("normal")["desired"], "off")
        self.assertFalse(self.docker.items)

    def test_effort_changes_apply_to_trials_without_reloading(self):
        self.call("start", variant=NANO)
        changed = self.call("save", variant=NANO, settings={"reasoning_effort": "max"})
        self.assertEqual(changed["reasoning_effort"], "max")
        self.call("start", variant=NANO)
        inactive = self.call("save", variant="nvfp4", settings={})
        self.assertEqual(inactive["qwen_variant"], "nvfp4")
        self.assertEqual(inactive["variant"], NANO)
        payload = b'data: {"choices":[{"delta":{"content":"OK"}}]}\n\ndata: [DONE]\n'
        with patch.object(client, "request", return_value=io.BytesIO(payload)) as request:
            response = self.call("trial", variant=NANO, trial={"kind": "chat", "question": "OK?"})
            self.assertEqual(response["text"], "OK")
            self.assertEqual(request.call_args.args[3]["reasoning_effort"], "max")
        self.assertEqual(len(self.docker.commands), 1)

    def test_private_launch_and_pair(self):
        result = self.call("start", variant="nvfp4", settings={"with_decision": True})
        self.assertTrue(result["chat_ready"] and result["decision_ready"])
        self.assertEqual(result["context_window"], 1048576)
        key = self.call("copy-key")["key"]
        self.assertNotIn(key, json.dumps(result))
        chat, decision = self.docker.commands
        self.assertIn("127.0.0.1:8000:8000", chat)
        self.assertIn("127.0.0.1:8002:8000", decision)
        for args in (chat, decision):
            self.assertNotIn(key, " ".join(args))
            self.assertIn("--pull=never", args)
            self.assertIn("--cap-drop=ALL", args)
            self.assertIn("--security-opt=no-new-privileges", args)
            self.assertIn("1000:1000", args)
            self.assertFalse({"host", "--privileged"}.intersection(args))
            self.assertEqual("--trust-remote-code" in args, args is chat)
            self.assertIn("HF_HUB_OFFLINE=1", args)
            self.assertNotIn("--trust-remote-code", recipes.flags(NANO, {}, 96))
            self.assertRegex(
                args[args.index("--entrypoint") + 2], r"^vllm/vllm-openai@sha256:[a-f0-9]{64}$"
            )
        self.call("start", variant="nvfp4")
        self.assertEqual(len(self.docker.commands), 2)
        standalone = self.call("start", variant=DECISION)
        self.assertFalse(standalone["chat_ready"])
        self.assertTrue(standalone["decision_ready"])
        self.assertEqual(standalone["context_window"], 8192)
        self.assertEqual(len(self.docker.items), 1)
        self.call("stop")
        self.assertFalse(self.docker.items)

    def test_stop_during_start_prevents_late_companion(self):
        self.health.return_value = "starting"
        with patch.object(main.time, "sleep", side_effect=lambda _: self.call("stop")):
            reply = self.call("start", variant=NANO, settings={"with_decision": True})
        self.assertEqual(reply["desired"], "off")
        self.assertFalse(self.docker.items)
        self.assertEqual(len(self.docker.commands), 1)

    def test_unprepared_switch_preserves_running_service(self):
        self.call("start", variant=QWEN)
        self.available.side_effect = lambda _, model: model != NANO
        with patch.object(assets, "fetch", side_effect=AssertionError):
            self.assertEqual(self.call("start", variant=NANO), {"error": "spark_prepare"})
            self.assertEqual(self.call("probe")["variant"], QWEN)
            self.assertFalse(self.docker.removed)

    def test_foreign_or_rebound_service_never_receives_key_or_control(self):
        self.call("start", variant=QWEN)
        item = next(iter(self.docker.items.values()))
        self.health.reset_mock()
        item["HostConfig"]["PortBindings"]["8000/tcp"][0]["HostIp"] = "0.0.0.0"
        self.assertEqual(self.call("probe"), {"error": "not_owned"})
        item["Config"]["Labels"][engine.LABEL] = "someone-else"
        self.assertEqual(self.call("stop"), {"error": "not_owned"})
        self.assertFalse(self.docker.removed)
        self.health.assert_not_called()

    def test_prepare_only_requested_assets(self):
        with patch.object(assets, "prepare") as prepare, patch.object(engine, "pull") as pull:
            self.call("prepare", variant=NANO, settings={"with_decision": True})
            self.assertEqual([c.args[1] for c in prepare.call_args_list], [NANO, DECISION])
            self.assertTrue(all(c.args[0] == recipes.NANO_IMAGE for c in pull.call_args_list))
            self.assertFalse(self.docker.commands)
            self.assertIsNone(self.call("probe")["preparing"])

    def test_explicit_cancellation_does_not_stop_existing_inference(self):
        self.call("start", variant=QWEN)

        def fake_pull(_image, check_cancel):
            self.call("cancel-prepare")
            check_cancel()

        with patch.object(engine, "pull", side_effect=fake_pull):
            self.assertEqual(self.call("prepare", variant=NANO), {"error": "spark_cancelled"})
        self.assertTrue(self.call("probe")["chat_ready"])
        self.assertFalse(self.docker.removed)


class DecisionReadiness(unittest.TestCase):
    def test_authenticated_health_checks_exact_model_and_checkpoint(self):
        value = {
            "model": DECISION,
            "checkpoint": decision_service.CHECKPOINT,
            "revision": decision_service.REVISION,
            "precision": "nvfp4",
            "state": "ready",
            "max_input_tokens": decision_service.MAX_INPUT_TOKENS,
        }
        for change, expected in (
            ({}, "ready"),
            ({"state": "starting"}, "starting"),
            ({"checkpoint": "another"}, "failed"),
            ({"model": "another"}, "failed"),
            ({"revision": "another"}, "failed"),
        ):
            with self.subTest(change=change):
                stream = io.BytesIO(json.dumps({**value, **change}).encode())
                with patch.object(client, "request", return_value=nullcontext(stream)) as call:
                    self.assertEqual(client.health(8002, "fixture", DECISION, 8192), expected)
                    call.assert_called_once_with(8002, "/health", "fixture")


class Adapters(unittest.IsolatedAsyncioTestCase):
    async def test_decision_warms_without_a_desktop_and_websockets_stay_closed(self):
        with patch.dict(sys.modules, {"decision_service": decision_service}):
            from spark.decision_vllm import Decisions

        async def lifespan(scope, receive, send):
            await send({"type": "lifespan.startup.complete"})

        with patch.object(Path, "read_bytes", return_value=b"x" * 64):
            decision = Decisions(lifespan)
            chat = codex_tools.CodexTools(lifespan)
        decision.warmup = AsyncMock()
        app = Mock()
        await decision({"type": "lifespan", "app": app}, None, AsyncMock())
        await decision.warm
        decision.warmup.assert_awaited_once_with(app.state.serving_structured_decisions)
        for adapter in (chat, decision):
            send = AsyncMock()
            await adapter({"type": "websocket"}, None, send)
            send.assert_awaited_once_with({"type": "websocket.close", "code": 1008})


class Transfers(unittest.TestCase):
    def test_no_remote_docker_context(self):
        env = {"DOCKER_HOST": "tcp://example.invalid", "DOCKER_CONTEXT": "away"}
        with patch.dict(os.environ, env), patch.object(engine.subprocess, "run") as run:
            run.return_value = Mock(returncode=0, stdout=b"ok")
            engine.docker("info")
            self.assertEqual(run.call_args.args[0], ["docker", "--context", "default", "info"])
            self.assertFalse(set(run.call_args.kwargs["env"]).intersection(env))

    def test_verified_data_only_and_reject_wrong_revision(self):
        repo, revision = recipes.SOURCES[recipes.QWEN]
        entries = [
            {"rfilename": name, "size": 1, "blobId": "a" * 40}
            for name in (
                "config.json",
                "model.safetensors",
                "setup.py",
                "unsafe.bin",
                "../file.json",
            )
        ]
        meta = {"id": repo, "sha": revision, "siblings": entries}
        self.assertEqual(
            set(assets.manifest(recipes.QWEN, meta)), {"model.safetensors", "config.json"}
        )
        with self.assertRaises(Failure):
            assets.manifest(recipes.QWEN, {**meta, "sha": "latest"})
        for url in (
            "http://huggingface.co/x",
            "https://hf.co.example.com/x",
            "https://example.org/x",
        ):
            with self.assertRaises(Failure):
                assets.HubRedirect().redirect_request(None, None, 302, "", {}, url)

    def test_provisioned_cache_is_reused_and_changes_invalidate_receipt(self):
        repo, revision = recipes.SOURCES[recipes.QWEN]
        contents = {"config.json": b"{}", "model.safetensors": b"fixture"}
        modules = {name: name.encode() for name in assets.QWEN_PROCESSOR}
        meta = {
            "id": repo,
            "sha": revision,
            "siblings": [
                {
                    "rfilename": name,
                    "size": len(data),
                    "lfs": {"sha256": hashlib.sha256(data).hexdigest()},
                }
                for name, data in contents.items()
            ],
        }

        def fetch(url, offset=0):
            if "/api/models/" in url:
                return io.BytesIO(json.dumps(meta).encode())
            reply = io.BytesIO(contents[url.rsplit("/", 1)[1]][offset:])
            reply.status = 200
            return reply

        with ExitStack() as stack:
            root = Path(stack.enter_context(tempfile.TemporaryDirectory())).resolve()
            pins = {k: (len(v), hashlib.sha256(v).hexdigest()) for k, v in modules.items()}
            stack.enter_context(patch.object(assets, "QWEN_PROCESSOR", pins))
            contents.update(modules)
            if os.name == "nt":
                stack.enter_context(patch.object(assets, "exclusive", return_value=nullcontext()))
            disk = stack.enter_context(patch.object(assets.shutil, "disk_usage"))
            disk.return_value.free = 2 * 1024**3
            api = stack.enter_context(patch.object(assets, "fetch", side_effect=fetch))
            assets.prepare(root, recipes.QWEN, Mock(), Mock())
            self.assertTrue(assets.prepared(root, recipes.QWEN))
            assets.prepare(root, recipes.QWEN, Mock(), Mock())
            self.assertEqual(api.call_count, 3 + len(modules))
            code = assets.folder(root, recipes.QWEN) / "processing_qwen4.py"
            code.write_bytes(b"x" * code.stat().st_size)
            self.assertFalse(assets.verified_processor(code.parent))
            self.assertFalse(assets.prepared(root, recipes.QWEN))
            code.write_bytes(modules[code.name])
            assets.prepare(root, recipes.QWEN, Mock(), Mock())
            self.assertTrue(assets.prepared(root, recipes.QWEN))
            (assets.folder(root, recipes.QWEN) / "config.json").write_bytes(b"edited")
            self.assertFalse(assets.prepared(root, recipes.QWEN))

    def test_partial_download_resume_and_integrity(self):
        data = b"fixture-data"
        sha = hashlib.sha256(data).hexdigest()
        with (
            tempfile.TemporaryDirectory() as tmp,
            patch.object(assets.shutil, "disk_usage") as disk,
        ):
            disk.return_value.free = 2 * 1024**3
            dest, part = Path(tmp) / "data", Path(tmp) / "data.partial"
            part.write_bytes(data[:3])
            reply = io.BytesIO(data[3:])
            reply.status = 206
            reply.headers = {"Content-Range": "bytes 3-11/12"}
            with patch.object(assets, "fetch", return_value=reply) as fetch:
                assets.download("fixture", dest, part, len(data), sha, Mock(), Mock())
                fetch.assert_called_once_with("fixture", 3)
            self.assertEqual(dest.read_bytes(), data)
            corrupt = io.BytesIO(b"x" * len(data))
            corrupt.status = 200
            with patch.object(assets, "fetch", return_value=corrupt), self.assertRaises(Failure):
                assets.download("fixture", dest, part, len(data), "0" * 64, Mock(), Mock())
            self.assertEqual(dest.read_bytes(), data)
            self.assertFalse(part.exists())

    def test_visible_ttft_and_decision_modes(self):
        chunks = [{"role": "assistant"}, {"reasoning": "internal"}, {"content": "OK"}]
        payload = (
            b"".join(
                b"data: " + json.dumps({"choices": [{"delta": ch}]}).encode() + b"\n\n"
                for ch in chunks
            )
            + b"data: [DONE]\n"
        )
        result = client.chat_stream(io.BytesIO(payload), time.perf_counter())
        self.assertEqual(result["text"], "OK")
        self.assertLessEqual(result["ttft_ms"], result["elapsed_ms"])
        for kind in ("noul", "choice", "score"):
            args = validated_request(
                {"type": kind, "context": "", "question": "Which?", "options": ["a", "b"]}
            )
            self.assertEqual(decision_payload(*args)["questions"]["decision"]["type"], kind)
