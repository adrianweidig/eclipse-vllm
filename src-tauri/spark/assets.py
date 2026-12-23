"""Anonymous, opt-in Hugging Face provisioning. Inference uses only local files."""

import hashlib
import json
import os
import re
import shutil
import urllib.parse
import urllib.request
from http.client import HTTPException

from . import Failure, exclusive, private, read_json, regular, write_json
from .recipes import DECISION, MISTRAL, QWEN, SOURCES

# Generic model files are data only. The Qwen processor is a separate, fixed
# dependency of this one revision. Never derive executable names from Hub data.
QWEN_PROCESSOR = {
    "tokenization_qwen4.py": (
        14766,
        "ce4252e2cbc736892abbb28b20270c3aa72246c42699367d926de1128e6eaa18",
    ),
    "encoding_qwen4.py": (
        32745,
        "65b904c1196040fce39387469b9c94a80d005a031eef441fdcdc282f2ee50ad7",
    ),
    "processing_qwen4.py": (
        31336,
        "8dc71255f89c3011b1b5ff58fc273b924c758a7cc08b80655a319d41b582bef8",
    ),
}
DATA_FILE = re.compile(
    r"[a-zA-Z0-9][a-zA-Z0-9_.-]{0,160}\.(json|jinja|safetensors|txt|tiktoken|model)"
)
BLOCK = 4 * 1024**2
HUB = "https://huggingface.co"
DECISION_BLOBS = {
    "config.json": "cdca349a1b12bedc79c4288fdbc824f734621428",
    "chat_template.jinja": "a79f5c1cff8be56fa416c5fb55940cfcc8c5fbfe",
    "decision.json": "08133f0f3d52673ae0fc6d6a1dbde36495e69974",
    "decision_template.jinja": "3d492d23a639821d11cab3ee6f1f1ccddcf53744",
    "special_tokens_map.json": "0d5c2c9dba131d5da20e58336dd09b022142ea50",
    "tokenizer_config.json": "74934ec0bfe54c04e708ac74ec9333828895d79e",
}
DECISION_WEIGHTS = {
    "model.safetensors": (
        7090089840,
        "a2da22b9a29275b583ada99ddbf7022c9d8c142c37a917c53ad1d7fb4db2c443",
    ),
    "tokenizer.json": (
        17077484,
        "623c34567aebb18582765289fbe23d901c62704d6518d71866e0e58db892b5b7",
    ),
}


class HubRedirect(urllib.request.HTTPRedirectHandler):
    def redirect_request(self, req, fp, code, msg, headers, newurl):
        parsed = urllib.parse.urlsplit(newurl)
        host = parsed.hostname or ""
        if (
            parsed.scheme != "https"
            or parsed.username is not None
            or parsed.port not in (443, None)
            or not (host == "huggingface.co" or host.endswith((".huggingface.co", ".hf.co")))
        ):
            raise Failure("spark_download")
        return super().redirect_request(req, fp, code, msg, headers, newurl)


def fetch(url, offset=0):
    headers = {"Range": f"bytes={offset}-"} if offset else {}
    request = urllib.request.Request(url, headers=headers)
    opener = urllib.request.build_opener(HubRedirect())
    return opener.open(request, timeout=90)


def manifest(model, meta):
    repo, revision = SOURCES[model]
    if meta["sha"] != revision or meta["id"] != repo:
        raise Failure("spark_integrity")
    files = {}
    for entry in meta["siblings"]:
        name = entry["rfilename"]
        if not DATA_FILE.fullmatch(name) or ".." in name:
            continue
        if (
            model == MISTRAL
            and name.endswith(".safetensors")
            and not name.startswith("consolidated")
        ):
            continue
        if model == DECISION and name not in DECISION_BLOBS and name not in DECISION_WEIGHTS:
            continue
        size = entry["size"]
        if type(size) is not int or not 0 <= size <= 80 * 1024**3 or name in files:
            raise Failure("spark_integrity")
        if entry.get("lfs"):
            digest = entry["lfs"]["sha256"]
            valid = re.fullmatch("[0-9a-f]{64}", digest)
        else:
            digest = entry["blobId"]
            valid = re.fullmatch("[0-9a-f]{40}", digest)
        if not valid:
            raise Failure("spark_integrity")
        files[name] = (size, digest)

    config = "params.json" if model == MISTRAL else "config.json"
    if (
        config not in files
        or not any(name.endswith(".safetensors") for name in files)
        or len(files) > 1024
        or sum(size for size, _ in files.values()) > 100 * 1024**3
    ):
        raise Failure("spark_integrity")
    if model == MISTRAL and (
        "tekken.json" not in files or "consolidated-00003-of-00004.safetensors" not in files
    ):
        raise Failure("spark_integrity")
    if model == DECISION and (
        any(files.get(name) != expected for name, expected in DECISION_WEIGHTS.items())
        or any(files.get(name, (0, ""))[1] != value for name, value in DECISION_BLOBS.items())
    ):
        raise Failure("spark_integrity")
    return files


def fingerprint(size, expected):
    if len(expected) == 64:
        return hashlib.sha256()
    # The Hub identifies small, non-LFS files by their Git blob IDs.
    return hashlib.sha1(f"blob {size}\0".encode("ascii"), usedforsecurity=False)


def hash_prefix(path, digest, check_cancel):
    if not path.exists():
        if path.is_symlink():
            raise Failure("spark_path")
        return 0
    size = regular(path).st_size
    with path.open("rb") as stream:
        for chunk in iter(lambda: stream.read(BLOCK), b""):
            check_cancel()
            digest.update(chunk)
    return size


def download(url, path, partial, size, expected, check_cancel, progress):
    """Continue an interrupted shard. Publish it only after checking every byte."""
    digest = fingerprint(size, expected)
    if (
        hash_prefix(path, digest, check_cancel) == size
        and path.exists()
        and digest.hexdigest() == expected
    ):
        return
    digest = fingerprint(size, expected)
    offset = hash_prefix(partial, digest, check_cancel)
    if offset > size:
        raise Failure("spark_integrity")
    if shutil.disk_usage(path.parent).free < size - offset + 1024**3:
        raise Failure("spark_space")
    if offset < size:
        with fetch(url, offset) as response:
            if response.status == 200:
                offset = 0
                digest = fingerprint(size, expected)
            elif (
                response.status != 206
                or response.headers.get("Content-Range") != f"bytes {offset}-{size - 1}/{size}"
            ):
                raise Failure("spark_download")
            with partial.open("ab" if offset else "wb") as stream:
                while offset < size:
                    check_cancel()
                    chunk = response.read(min(BLOCK, size - offset))
                    if not chunk:
                        raise Failure("spark_download")
                    stream.write(chunk)
                    digest.update(chunk)
                    offset += len(chunk)
                    progress(offset)
                if response.read(1):
                    raise Failure("spark_integrity")
                stream.flush()
                os.fsync(stream.fileno())
                if size >= BLOCK and hasattr(os, "posix_fadvise"):
                    try:
                        os.posix_fadvise(stream.fileno(), 0, 0, os.POSIX_FADV_DONTNEED)
                    except OSError:
                        pass
    elif size == 0:
        partial.touch(mode=0o600)
    if digest.hexdigest() != expected:
        partial.unlink(missing_ok=True)
        raise Failure("spark_integrity")
    os.replace(partial, path)


def folder(root, model):
    return root / "models" / SOURCES[model][1] / "weights"


def stamp(file):
    metadata = regular(file)
    return [metadata.st_size, metadata.st_mtime_ns, metadata.st_ctime_ns, metadata.st_ino]


def verified_processor(path):
    """Recheck every byte of executable dependencies even with a cache receipt."""
    for name, (size, digest) in QWEN_PROCESSOR.items():
        file = path / name
        if regular(file).st_size != size or hashlib.sha256(file.read_bytes()).hexdigest() != digest:
            return False
    return True


def prepared(root, model):
    """Cheap cache check at start. Changed files need another explicit preparation."""
    path = folder(root, model)
    try:
        if path.resolve() != path or not path.is_dir():
            return False
        receipt = read_json(path.parent / "verified.json")
        files = receipt["files"]
        return (
            receipt["source"] == list(SOURCES[model])
            and bool(files)
            and {f.name for f in path.iterdir()} == set(files)
            and (model != QWEN or verified_processor(path))
            and all(
                (DATA_FILE.fullmatch(name) or (model == QWEN and name in QWEN_PROCESSOR))
                and stamp(path / name) == info
                for name, info in files.items()
            )
        )
    except (Failure, OSError, TypeError, ValueError, KeyError):
        return False


def prepare(root, model, check_cancel, progress):
    private(root / "models")
    work = private(folder(root, model).parent)
    path = private(work / "weights")
    if prepared(root, model):
        return
    with exclusive(work / "prepare.lock"):
        repo, revision = SOURCES[model]
        try:
            with fetch(f"{HUB}/api/models/{repo}/revision/{revision}?blobs=true") as response:
                raw = response.read(2 * 1024**2 + 1)
                if len(raw) > 2 * 1024**2:
                    raise Failure("spark_integrity")
                files = manifest(model, json.loads(raw))
            if model == QWEN:
                files.update(QWEN_PROCESSOR)
            total = sum(size for size, _ in files.values())
            completed = 0
            progress(completed, total)
            for name, (size, expected) in files.items():
                check_cancel()
                url = f"{HUB}/{repo}/resolve/{revision}/{name}"
                download(
                    url,
                    path / name,
                    work / (name + ".partial"),
                    size,
                    expected,
                    check_cancel,
                    lambda count, start=completed: progress(start + count, total),
                )
                completed += size
                progress(completed, total)
            if set(files) != {f.name for f in path.iterdir()}:
                raise Failure("spark_integrity")
            write_json(
                work / "verified.json",
                {
                    "source": list(SOURCES[model]),
                    "files": {name: stamp(path / name) for name in files},
                },
            )
        except (HTTPException, OSError, ValueError, KeyError, TypeError) as exc:
            raise Failure("spark_download") from exc
