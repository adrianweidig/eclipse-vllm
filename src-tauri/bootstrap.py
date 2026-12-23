"""Install the embedded, versioned helper in the current WSL user's home."""

import json
import os
import stat
import sys
import tempfile
from pathlib import Path


def deploy(version, sources):
    if os.getuid() == 0:
        raise PermissionError("Use a regular WSL user")
    os.umask(0o077)
    home = Path.home()
    if not home.is_absolute() or home.resolve() != home or home.stat().st_uid != os.getuid():
        raise PermissionError
    current = home
    for part in (".local", "share", "eclipse-vllm", "runtime", version, "spark"):
        current = current / part
        current.mkdir(mode=0o700, exist_ok=True)
        meta = current.lstat()
        mask = 0o022 if part in {".local", "share"} else 0o077
        if not stat.S_ISDIR(meta.st_mode) or meta.st_uid != os.getuid() or meta.st_mode & mask:
            raise PermissionError
    for name, source in sources.items():
        path = current / (name + ".py")
        data = source.encode()
        try:
            meta = path.lstat()
            if not stat.S_ISREG(meta.st_mode) or meta.st_nlink != 1 or meta.st_uid != os.getuid():
                raise PermissionError
            if meta.st_size == len(data) and path.read_bytes() == data:
                continue
        except FileNotFoundError:
            pass
        with tempfile.NamedTemporaryFile(dir=current, delete=False) as handle:
            stage = Path(handle.name)
            try:
                handle.write(data)
                handle.close()
                os.replace(stage, path)
            finally:
                stage.unlink(missing_ok=True)
    return current.parent


def eclipse(version, sources, payload):
    try:
        # Only the bundled modules are installed. Profile data is JSON, never source.
        root = deploy(version, json.loads(bytes.fromhex(sources)))
        sys.path.insert(0, str(root))
        from spark.main import run

        result = run(json.loads(bytes.fromhex(payload)))
        print(json.dumps(result, allow_nan=False, separators=(",", ":")))
    except (PermissionError, OSError):
        print('{"error":"spark_path"}')
