"""Control boundaries of the Linux helper. No Docker daemon or GPU required."""

import importlib.util
import tempfile
import unittest
from pathlib import Path
from unittest.mock import patch

SRC = Path(__file__).resolve().parents[1] / "src-tauri" / "host.py"
spec = importlib.util.spec_from_file_location("eclipse_host", SRC)
host = importlib.util.module_from_spec(spec)
spec.loader.exec_module(host)

PROFILE = {
    "id": "1d90106b-a1ec-453d-88a2-f108abb7abc3",
    "model": "Qwen/Qwen3-0.6B",
    "image": "vllm/vllm-openai:v0.35.0",
    "port": 8010,
    "context": 8192,
    "gpu": 80,
    "parallel": 4,
    "offload": 0,
    "kv": "auto",
}
ATTACHED = {"serviceType": "docker", "service": "test-llm"}
CID = "a" * 64


class HostTest(unittest.TestCase):
    def test_build_loopback_only(self):
        with patch.object(host, "hub", return_value=Path.cwd().resolve() / "cache"):
            args = host.launch_args(PROFILE)
            self.assertIn("127.0.0.1:8010:8000", args)
            self.assertEqual(args[args.index("--entrypoint") + 1], "vllm")
            self.assertNotIn("--privileged", args)
            self.assertNotIn("--trust-remote-code", args)
            self.assertNotIn("--ipc=host", args)
            for k, value in (
                ("context", 0),
                ("gpu", 100),
                ("model", "--option"),
                ("image", "example/other:1"),
                ("port", "8000;"),
            ):
                with self.assertRaises(host.Failure):
                    host.launch_args({**PROFILE, k: value})

    def test_no_service_replacement(self):
        for state in ("exited", "running"):
            line = f"{CID} /test-llm vllm/vllm-openai:v0.35.0 {state} false"
            for op in ["start"] if state == "exited" else ["stop", "restart"]:
                with (
                    self.subTest(op=op),
                    patch.object(host, "docker", side_effect=[(0, line), (0, "")]) as docker,
                ):
                    self.assertEqual(host.existing(ATTACHED, op), {"result": op})
                    self.assertEqual(docker.call_args.args[0], op)
                    self.assertEqual(docker.call_args.args[-1], CID)
                    self.assertEqual(docker.call_count, 2)

    def test_foreign_or_ephemeral_containers_cannot_be_controlled(self):
        for image, ephemeral in (("other/image:v1", "false"), ("vllm/vllm-openai:latest", "true")):
            with patch.object(
                host, "docker", return_value=(0, f"{CID} /test-llm {image} running {ephemeral}")
            ) as docker:
                with self.assertRaises(host.Failure):
                    host.existing(ATTACHED, "stop")
                self.assertEqual(docker.call_count, 1)
        with patch.object(host, "docker", return_value=(0, f"{CID} running other")):
            self.assertEqual(host.owned(PROFILE), (None, "foreign"))

    def test_spark_services_are_managed_only_through_their_profile(self):
        tagged = f"{CID} /test-llm vllm/vllm-openai:v0.35.0 running false paired"
        with patch.object(host, "docker", return_value=(0, tagged)) as docker:
            with self.assertRaises(host.Failure):
                host.existing(ATTACHED, "stop")
            self.assertIn("eclipse-vllm.spark", docker.call_args.args[3])
            self.assertIn("eclipse-vllm.decision", docker.call_args.args[3])
            self.assertEqual(docker.call_count, 1)

    def test_systemd_checks_target_and_executable(self):
        unit = {"service": "lab-vllm.service", "serviceType": "user"}
        report = "Id=lab-vllm.service\nLoadState=loaded\nActiveState=active\nExecStart={ path=/opt/bin/vllm ; argv[]=vllm serve org/model ; }"
        with patch.object(host, "systemctl", side_effect=[(0, report), (0, "")]) as ctl:
            host.existing(unit, "restart")
            self.assertEqual(
                ctl.call_args.args, ("user", "--no-block", "restart", "lab-vllm.service")
            )
        with patch.object(
            host, "systemctl", return_value=(0, report.replace("/opt/bin/vllm", "/opt/bin/other"))
        ) as ctl:
            with self.assertRaises(host.Failure):
                host.existing(unit, "stop")
            self.assertEqual(ctl.call_count, 1)
        with self.assertRaises(host.Failure):
            host.existing(dict(unit, service="--all"), "stop")

    def test_cache_detection(self):
        with (
            tempfile.TemporaryDirectory() as tmp,
            # Windows runners may expose the short (8.3) form of TEMP.
            # Use a canonical fixture, just like the trusted Linux cache.
            patch.object(host, "hub", return_value=Path(tmp).resolve()),
        ):
            parent = Path(tmp) / "models--team--example" / "snapshots" / "test"
            parent.mkdir(parents=True)
            (parent / "config.json").touch()
            (Path(tmp) / "models--incomplete--other").mkdir()
            self.assertEqual(host.inventory(), ["team/example"])
            with patch.object(Path, "resolve", return_value=Path(tmp) / "elsewhere"):
                self.assertEqual(host.inventory(), [])

    def test_metrics_and_unavailable_api(self):
        raw = 'vllm:num_requests_running{model_name="org/name"} 2\nvllm:num_requests_waiting 3\nvllm:kv_cache_usage_perc 0.125\n'
        self.assertEqual(host.metrics(raw), {"active": 2, "waiting": 3, "cache": 0.125})
        with (
            patch.object(host, "gpu_load", return_value=None),
            patch.object(host, "owned", return_value=(None, "absent")),
            patch.object(host, "read_api", return_value=(0, "")),
        ):
            self.assertEqual(host.probe(PROFILE, False)["state"], "offline")


if __name__ == "__main__":
    unittest.main()
