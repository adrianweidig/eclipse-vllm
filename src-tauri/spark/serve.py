"""Container-only entry point. Keep the bearer out of argv and Docker metadata."""

import os
import re
import sys
from pathlib import Path

if __name__ == "__main__":
    key = Path("/run/secrets/eclipse_api_key").read_text("ascii").strip()
    if not re.fullmatch(r"[a-f0-9]{64}", key):
        raise SystemExit("Missing Eclipse API key")
    os.environ["VLLM_API_KEY"] = key
    if os.environ.get("ECLIPSE_MISTRAL") == "1":
        os.execv(
            sys.executable, [sys.executable, "-B", "/opt/eclipse/mistral_loader.py", *sys.argv[1:]]
        )
    else:
        os.execvp("vllm", ["vllm", *sys.argv[1:]])
