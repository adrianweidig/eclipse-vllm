"""One-shot RTX Spark host commands, called by the Eclipse desktop application."""

import json
import os
import stat
import tempfile
from contextlib import contextmanager
from pathlib import Path


class Failure(Exception):
    """Fixed, non-sensitive failure code suitable for returning to the desktop."""


def private(path: Path) -> Path:
    """A bind-mount source must be a real private directory, never a link."""
    if (
        not path.is_absolute()
        or path.resolve() != path
        or any(char in str(path) for char in ',"\r\n')
    ):
        raise Failure("spark_path")
    path.mkdir(mode=0o700, parents=True, exist_ok=True)
    metadata = path.lstat()
    if not stat.S_ISDIR(metadata.st_mode) or path.resolve() != path:
        raise Failure("spark_path")
    if hasattr(os, "getuid") and (metadata.st_uid != os.getuid() or metadata.st_mode & 0o077):
        raise Failure("spark_path")
    return path


def regular(path: Path) -> os.stat_result:
    metadata = path.lstat()
    if not stat.S_ISREG(metadata.st_mode) or metadata.st_nlink != 1:
        raise Failure("spark_path")
    return metadata


def read_json(path: Path):
    if regular(path).st_size > 1024**2:
        raise Failure("spark_state")
    return json.loads(path.read_bytes())


def write_json(path: Path, data: dict):
    with tempfile.NamedTemporaryFile(mode="w", dir=path.parent, delete=False) as handle:
        temp = Path(handle.name)
        try:
            json.dump(data, handle, allow_nan=False, sort_keys=True)
            handle.flush()
            os.fsync(handle.fileno())
            handle.close()
            os.replace(temp, path)
        finally:
            temp.unlink(missing_ok=True)


@contextmanager
def exclusive(path: Path, *, wait=False):
    # Reads use atomic JSON snapshots. Only mutations have to take the lock.
    import fcntl

    fd = os.open(path, os.O_CREAT | os.O_RDWR | os.O_NOFOLLOW, 0o600)
    try:
        try:
            fcntl.flock(fd, fcntl.LOCK_EX if wait else fcntl.LOCK_EX | fcntl.LOCK_NB)
        except BlockingIOError as exc:
            raise Failure("busy") from exc
        yield
    finally:
        os.close(fd)
