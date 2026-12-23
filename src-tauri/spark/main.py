"""Request dispatcher for the optional, standalone RTX Spark profile."""

import os
import platform
import re
import secrets
import time
from pathlib import Path

from . import (
    Failure,
    assets,
    client,
    engine,
    exclusive,
    private,
    read_json,
    recipes,
    regular,
    write_json,
)
from .decision_service import MAX_INPUT_TOKENS
from .recipes import DECISION, MISTRAL, QWEN

ACTIONS = {
    "probe",
    "info",
    "save",
    "prepare",
    "cancel-prepare",
    "start",
    "stop",
    "gaming",
    "normal",
    "trial",
    "copy-key",
    "toggle-display",
}
DEFAULT = recipes.QWEN_VARIANTS[0]
PAIR_TIMEOUT = 15 * 60


def launch_options(settings):
    """Effort is a request-level choice, independent of GPU residency."""
    return {k: v for k, v in settings.items() if k != "reasoning_effort"}


def effective_options(item, state):
    settings = item["settings"].copy()
    if "reasoning_effort" in settings:
        saved = state["model_options"].get(item["variant"], {})
        settings["reasoning_effort"] = saved.get("reasoning_effort", settings["reasoning_effort"])
    return settings


class Downloads:
    """A separate lock keeps a multi-GB download from blocking power controls."""

    def __init__(self, base):
        self.lock = base / "prepare.lock"
        self.report = base / "progress.json"
        self.cancel = base / "cancel.json"

    def current(self):
        try:
            if self.report.exists():
                with exclusive(self.lock):
                    return None  # Stale report after an interrupted Python process.
        except Failure as exc:
            if str(exc) != "busy":
                raise
            try:
                data = read_json(self.report)
                data.pop("nonce", None)
                return data
            except FileNotFoundError:
                pass
        return None

    def stop(self):
        if self.report.exists():
            try:
                write_json(self.cancel, {"nonce": read_json(self.report)["nonce"]})
            except FileNotFoundError:
                pass

    def prepare(self, root, variant, settings):
        nonce = secrets.token_hex(16)
        last_write = 0

        def check_cancel():
            if self.cancel.exists() and read_json(self.cancel).get("nonce") == nonce:
                raise Failure("spark_cancelled")

        def progress(done, total, stage="weights"):
            nonlocal last_write
            now = time.monotonic()
            if done in (0, total) or now - last_write >= 1:
                write_json(
                    self.report,
                    {
                        "nonce": nonce,
                        "model": model,
                        "stage": stage,
                        "downloaded_bytes": done,
                        "total_bytes": total,
                    },
                )
                last_write = now

        with exclusive(self.lock):
            try:
                engine.cuda_gib(variant, settings)
                for model in recipes.components(variant, settings):
                    progress(0, 0, "image")
                    check_cancel()
                    engine.pull(recipes.IMAGES[model], check_cancel)
                    assets.prepare(root, model, check_cancel, progress)
            finally:
                self.report.unlink(missing_ok=True)
                self.cancel.unlink(missing_ok=True)


class Profile:
    def __init__(self, req):
        ident = req["id"]
        ports = {"chat": req.get("port", 8000), "decision": req.get("decisionPort", 8002)}
        if (
            not isinstance(ident, str)
            or not re.fullmatch(r"[a-f0-9]{8}(?:-[a-f0-9]{4}){3}-[a-f0-9]{12}", ident)
            or any(type(p) is not int or not 1024 <= p <= 65535 for p in ports.values())
            or ports["chat"] == ports["decision"]
        ):
            raise Failure("invalid")
        engine.user()
        self.id = ident
        self.ports = ports
        self.root = private(Path.home() / ".local" / "share" / "eclipse-vllm")
        self.base = private(private(self.root / "profiles") / ident)
        self.file = self.base / "state.json"
        self.lock = self.base / "control.lock"
        self.downloads = Downloads(self.base)

    def state(self):
        if not self.file.exists():
            return {
                "desired": "off",
                "profile": "normal",
                "variant": DEFAULT,
                "qwen_variant": DEFAULT,
                "model_options": {},
            }
        state = read_json(self.file)
        if (
            state["desired"] not in ("on", "off")
            or state["profile"] not in ("normal", "gaming")
            or state["variant"] not in recipes.RANGES
            or state["qwen_variant"] not in recipes.QWEN_VARIANTS
        ):
            raise Failure("spark_state")
        for variant, settings in state["model_options"].items():
            recipes.validate(variant, settings)
        return state

    def key(self, create=False):
        path = self.base / "api.key"
        if create and not path.exists():
            fd = os.open(path, os.O_CREAT | os.O_EXCL | os.O_WRONLY, 0o600)
            with os.fdopen(fd, "w", encoding="ascii") as output:
                output.write(secrets.token_hex(32))
        if not path.exists():
            raise Failure("spark_key")
        metadata = regular(path)
        if metadata.st_size != 64 or (
            os.name == "posix" and (metadata.st_mode & 0o077 or metadata.st_uid != os.getuid())
        ):
            raise Failure("spark_key")
        value = path.read_text("ascii")
        if not re.fullmatch("[0-9a-f]{64}", value):
            raise Failure("spark_key")
        return value

    def containers(self):
        return {role: engine.inspect(self.id, role) for role in engine.ROLES}

    def health(self, item):
        if not item:
            return "off"
        if not item["running"]:
            return "failed"
        model = recipes.model(item["variant"])
        context = item["settings"].get("context_window", MAX_INPUT_TOKENS)
        return client.health(item["port"], self.key(), model, context)

    def prepared(self):
        images, result = {}, {}
        for model, image in recipes.IMAGES.items():
            ready = assets.prepared(self.root, model)
            if ready and image not in images:
                images[image] = engine.installed(image)
            result[model] = ready and images[image]
        return {v: result[recipes.model(v)] for v in recipes.RANGES}

    def probe(self, full=False):
        state = self.state()
        report = {"preparing": self.downloads.current(), "docker": True, "detail": ""}
        try:
            owned = self.containers()
            report["prepared"] = self.prepared()
        except Failure as exc:
            if str(exc) != "docker":
                raise
            owned = dict.fromkeys(engine.ROLES)
            report.update(
                docker=False, prepared=dict.fromkeys(recipes.RANGES, False), detail="docker"
            )

        live = owned["chat"] or owned["decision"]
        variant = live["variant"] if live else state["variant"]
        model = recipes.model(variant)
        settings = (
            effective_options(live, state)
            if live
            else recipes.validate(variant, state["model_options"].get(variant, {}))
        )
        context = settings.get("context_window", MAX_INPUT_TOKENS)
        chat, decision = self.health(owned["chat"]), self.health(owned["decision"])
        pair = settings.get("with_decision", False)
        if not report["docker"]:
            phase = "unavailable"
        elif not live:
            phase = "paused" if state["profile"] == "gaming" and state["desired"] == "on" else "off"
        elif (
            "failed" in (chat, decision)
            or pair
            and owned["decision"]
            and owned["decision"]["parent"] != live["cid"]
        ):
            phase = "failed"
        elif model == DECISION:
            phase = decision
        elif (
            pair
            and not owned["decision"]
            and (state.get("pending") != live["cid"] or time.time() > state.get("pending_until", 0))
        ):
            phase = "failed"
        elif pair and decision != "ready":
            phase = "starting"
        else:
            phase = chat

        effort = settings.get("reasoning_effort")
        names = {QWEN: "Qwen 4 FP4", MISTRAL: "Mistral 5 Nano", DECISION: "NVIDIA Decision"}
        capabilities = [] if model == DECISION else ["chat", "tools"]
        if model == QWEN:
            capabilities += ["vision", "video"]
        if settings.get("vision"):
            capabilities.append("vision")
        if pair or model == DECISION:
            capabilities.append("decision")
        concurrency = (
            recipes.mistral_sequences(settings)
            if model == MISTRAL
            else settings.get("max_num_seqs", 8)
        )
        report.update(
            state=phase,
            ready=phase == "ready",
            chat_ready=chat == "ready",
            decision_ready=decision == "ready",
            variant=variant,
            qwen_variant=state["qwen_variant"],
            settings=settings,
            keep_display=state.get("keep_display", True),
            model_options=state["model_options"],
            desired=state["desired"],
            profile=state["profile"],
            model=model,
            model_name=names[model],
            capabilities=capabilities,
            quant="mxfp4" if model == MISTRAL else "nvfp4",
            context_window=context,
            reasoning_effort="xhigh" if effort == "auto" else effort,
            concurrency_limit=concurrency,
            active=0,
            queued=0,
            cache_usage=None,
            port=self.ports["chat"],
            decisionPort=self.ports["decision"],
        )
        if live and phase == "ready":
            report.update(client.metrics(live["port"], self.key()))
        if full:
            report.update(
                arch=platform.machine(),
                ranges=recipes.RANGES,
                download_gb={v: recipes.DOWNLOAD_GB[recipes.model(v)] for v in recipes.RANGES},
            )
        return report

    def trial(self, req):
        data = req["trial"]
        if not isinstance(data, dict):
            raise Failure("invalid")
        role = "chat" if data.get("kind") == "chat" else "decision"
        item = engine.inspect(self.id, role)
        if not item or (role == "chat" and req.get("variant", item["variant"]) != item["variant"]):
            raise Failure("spark_offline")
        if self.health(item) != "ready":
            raise Failure("spark_offline")
        return client.trial(
            item["port"],
            self.key(),
            recipes.model(item["variant"]),
            effective_options(item, self.state()),
            data,
        )

    def stop(self, state, gaming):
        if gaming:
            state["profile"] = "gaming"
        else:
            state["desired"] = "off"
            state.pop("resume", None)
        state.pop("pending", None)
        write_json(self.file, state)
        owned = self.containers()
        for role in ("decision", "chat"):
            engine.remove(owned[role])

    def start(self, state, variant, settings):
        # Validate all inputs and dependencies before unloading a working service.
        needed = recipes.components(variant, settings)
        if any(
            not assets.prepared(self.root, m) or not engine.installed(recipes.IMAGES[m])
            for m in needed
        ):
            raise Failure("spark_prepare")
        owned = self.containers()
        role = "decision" if variant == DECISION else "chat"
        item = owned[role]
        paired = bool(settings.get("with_decision"))
        same = bool(
            item
            and item["running"]
            and item["variant"] == variant
            and not item["parent"]
            and launch_options(item["settings"]) == launch_options(settings)
            and item["port"] == self.ports[role]
        )
        partner = owned["decision"]
        matched = bool(
            paired
            and same
            and partner
            and partner["running"]
            and partner["parent"] == item["cid"]
            and partner["port"] == self.ports["decision"]
        )
        state.update(
            desired="on", profile="normal", resume={"variant": variant, "settings": settings}
        )
        self.key(create=not any(owned.values()))
        if same and (matched or (not paired and sum(bool(c) for c in owned.values()) == 1)):
            state.pop("pending", None)
            write_json(self.file, state)
            return None

        cuda = engine.cuda_gib(variant, settings)
        ports = {self.ports[role]}
        if paired:
            ports.add(self.ports["decision"])
        for port in ports - {c["port"] for c in owned.values() if c and c["running"]}:
            engine.available(port)
        cmd = engine.command(self.root, self.id, self.ports[role], variant, settings, cuda)
        for previous in ("decision", "chat"):
            if not (same and role == previous):
                engine.remove(owned[previous])
        cid = item["cid"] if same else engine.launch(cmd)
        state.pop("pending", None)
        if paired:
            state["pending"] = cid
            state["pending_until"] = time.time() + PAIR_TIMEOUT
        write_json(self.file, state)
        return (cid, cuda) if paired else None

    def finish_pair(self, cid, cuda):
        """Wait outside the control lock. A manual stop or switch cancels this launch."""
        deadline = time.monotonic() + PAIR_TIMEOUT
        while time.monotonic() < deadline:
            if self.state().get("pending") != cid:
                return
            chat = engine.inspect(self.id, "chat")
            if not chat or chat["cid"] != cid or not chat["running"]:
                raise Failure("spark_start")
            phase = self.health(chat)
            if phase == "failed":
                raise Failure("spark_start")
            if phase == "ready":
                break
            time.sleep(2)
        else:
            raise Failure("spark_timeout")

        with exclusive(self.lock, wait=True):
            state = self.state()
            if (
                state.get("pending") != cid
                or state["desired"] != "on"
                or state["profile"] != "normal"
            ):
                return
            owned = self.containers()
            chat = owned["chat"]
            if (
                not chat
                or chat["cid"] != cid
                or self.health(chat) != "ready"
                or not chat["settings"].get("with_decision")
                or owned["decision"]
            ):
                raise Failure("spark_start")
            engine.available(self.ports["decision"])
            args = engine.command(
                self.root, self.id, self.ports["decision"], DECISION, {}, cuda, parent=cid
            )
            engine.launch(args)
            state.pop("pending")
            write_json(self.file, state)

    @staticmethod
    def selection(req, state):
        variant = req["variant"]
        if not isinstance(variant, str):
            raise Failure("invalid")
        options = req.get("settings", state["model_options"].get(variant, {}))
        return variant, recipes.validate(variant, options)

    def dispatch(self, req):
        action = req["action"]
        pending = None
        if action in ("probe", "info"):
            return self.probe(full=action == "info")
        if action == "trial":
            return self.trial(req)
        if action == "copy-key":
            with exclusive(self.lock):
                return {"key": self.key(create=not any(self.containers().values()))}
        if action == "prepare":
            self.downloads.prepare(self.root, *self.selection(req, self.state()))
        elif action == "cancel-prepare":
            self.downloads.stop()
        else:
            with exclusive(self.lock, wait=action in ("stop", "gaming")):
                state = self.state()
                if action in ("stop", "gaming"):
                    self.stop(state, action == "gaming")
                elif action == "toggle-display":
                    state["keep_display"] = not state.get("keep_display", True)
                    write_json(self.file, state)
                elif action == "normal":
                    if (
                        state["profile"] == "gaming"
                        and state["desired"] == "on"
                        and state.get("resume")
                    ):
                        target = state["resume"]
                        pending = self.start(
                            state, target["variant"], effective_options(target, state)
                        )
                    else:
                        state["profile"] = "normal"
                        write_json(self.file, state)
                elif action in ("start", "save"):
                    variant, settings = self.selection(req, state)
                    state["variant"] = variant
                    state["model_options"][variant] = settings
                    if variant in recipes.QWEN_VARIANTS:
                        state["qwen_variant"] = variant
                    if action == "start":
                        pending = self.start(state, variant, settings)
                    else:
                        write_json(self.file, state)
        if pending:
            try:
                self.finish_pair(*pending)
            except Failure:
                with exclusive(self.lock, wait=True):
                    state = self.state()
                    if state.get("pending") == pending[0]:
                        state.pop("pending")
                        write_json(self.file, state)
                raise
        return self.probe()


def run(req):
    """The Rust bridge never receives Docker output, stack traces or signed URLs."""
    if (
        not isinstance(req, dict)
        or not isinstance(req.get("action"), str)
        or req["action"] not in ACTIONS
    ):
        return {"error": "invalid"}
    previous = os.umask(0o077)
    try:
        return Profile(req).dispatch(req)
    except Failure as exc:
        return {"error": str(exc)}
    except (OSError, ValueError, TypeError, KeyError, IndexError, AttributeError, RuntimeError):
        return {"error": "spark_state"}
    finally:
        os.umask(previous)
