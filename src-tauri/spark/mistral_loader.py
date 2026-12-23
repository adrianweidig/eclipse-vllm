"""Process-local adapters for the pinned Mistral vLLM image on RTX Spark."""

import os
import re
import sys
from pathlib import PurePosixPath


def for_eclipse(original):
    def open_shard(filename, *args, **kwargs):
        # A single 20 GB copy-on-write mapping may exceed the WSL guest's memory.
        # read-only pread serves individual tensors, including their original dtype.
        if re.fullmatch(
            r"/model/consolidated-\d{5}-of-\d{5}\.safetensors", str(PurePosixPath(filename))
        ):
            kwargs.setdefault("backend", "pread")
        return original(filename, *args, **kwargs)

    return open_shard


class SSDRows:
    """Gather BF16 input embeddings from the existing read-only checkpoint."""

    def __init__(self, path, shape=(262144, 3072)):
        import json

        self.path = PurePosixPath(path)
        self.shape = shape
        self.row_bytes = shape[1] * 2
        self.fd = os.open(path, os.O_RDONLY | os.O_CLOEXEC)
        try:
            header_size = int.from_bytes(self.read_exact(0, 8), "little")
            if not 0 < header_size <= 32 * 1024**2:
                raise ValueError("Invalid safetensors header size")
            entry = json.loads(self.read_exact(8, header_size))["tok_embeddings.weight"]
            start, end = entry["data_offsets"]
            self.offset = 8 + header_size + start
            if (
                entry["dtype"] != "BF16"
                or tuple(entry["shape"]) != shape
                or start < 0
                or end - start != shape[0] * self.row_bytes
                or 8 + header_size + end > os.fstat(self.fd).st_size
            ):
                raise ValueError("Unexpected Mistral input embedding format or bounds")
        except Exception:
            os.close(self.fd)
            raise

    def read_exact(self, offset, size):
        data = os.pread(self.fd, size, offset)
        if len(data) != size:
            raise OSError("Short read from Mistral SSD input embedding")
        return data

    def gather(self, token_ids):
        rows = {}
        output = bytearray(len(token_ids) * self.row_bytes)
        for position, token in enumerate(token_ids):
            if not isinstance(token, int) or not 0 <= token < self.shape[0]:
                raise ValueError(f"Invalid Mistral SSD embedding token ID: {token}")
            if token not in rows:
                rows[token] = self.read_exact(self.offset + token * self.row_bytes, self.row_bytes)
            start = position * self.row_bytes
            output[start : start + self.row_bytes] = rows[token]
        return output

    def close(self):
        os.close(self.fd)


def omit_ssd_tensor(original, reader, torch):
    """Keep the weight name in vLLM's normal verification, but load only a marker."""

    class Shard:
        def __init__(self, shard):
            self.shard = shard

        def __enter__(self):
            self.handle = self.shard.__enter__()
            return self

        def __exit__(self, *exc):
            return self.shard.__exit__(*exc)

        def __getattr__(self, name):
            return getattr(self.handle, name)

        def get_tensor(self, name):
            if name == "tok_embeddings.weight":
                marker = torch.empty(0, dtype=torch.bfloat16, device="cpu")
                marker.eclipse_mistral_ssd = True
                return marker
            return self.handle.get_tensor(name)

    def open_shard(filename, *args, **kwargs):
        result = original(filename, *args, **kwargs)
        return Shard(result) if PurePosixPath(filename) == reader.path else result

    return open_shard


def configure_ssd_embedding(weight_utils):
    import atexit
    import json

    import torch
    from vllm.model_executor.layers.vocab_parallel_embedding import (
        UnquantizedEmbeddingMethod,
        VocabParallelEmbedding,
    )
    from vllm.models.mistral.mistral5.nvidia import model, mtp

    with open("/model/params.json", encoding="utf-8") as source:
        config = json.load(source)
    if config.get("tied_embeddings") is not False:
        raise RuntimeError("Mistral SSD embedding requires an independent LM head")
    reader = SSDRows("/model/consolidated-00003-of-00004.safetensors")
    atexit.register(reader.close)

    class DiskEmbeddingMethod(UnquantizedEmbeddingMethod):
        def create_weights(
            self,
            layer,
            input_size_per_partition,
            output_partition_sizes,
            input_size,
            output_size,
            params_dtype,
            **attrs,
        ):
            if (input_size, output_size) != (
                reader.shape[1],
                reader.shape[0],
            ) or params_dtype != torch.bfloat16:
                raise RuntimeError("Unsupported Mistral SSD embedding dimensions or dtype")
            # Preserve the normal checkpoint parameter name without reserving the table.
            weight = torch.nn.Parameter(
                torch.empty(0, dtype=params_dtype, device="cpu"), requires_grad=False
            )
            weight.weight_loader = attrs["weight_loader"]
            layer.register_parameter("weight", weight)

        def embedding(self, layer, input_ids):
            if not layer.ssd_loaded:
                raise RuntimeError("Mistral SSD input embedding was not verified at model loading")
            if torch.compiler.is_compiling() or (
                input_ids.is_cuda and torch.cuda.is_current_stream_capturing()
            ):
                raise RuntimeError("Mistral SSD embedding requires --enforce-eager")
            shape = (*input_ids.shape, reader.shape[1])
            if input_ids.numel() == 0:
                return torch.empty(shape, dtype=torch.bfloat16, device=input_ids.device)
            ids = input_ids.detach().to("cpu").reshape(-1).tolist()
            data = reader.gather(ids)
            return torch.frombuffer(data, dtype=torch.bfloat16).reshape(shape).to(input_ids.device)

    class DiskEmbedding(VocabParallelEmbedding):
        def __init__(self, *args, **kwargs):
            if kwargs.get("quant_config") is not None or kwargs.get("quant_method") is not None:
                raise RuntimeError(
                    "Mistral SSD embedding supports only unquantized BF16 input rows"
                )
            kwargs["quant_method"] = DiskEmbeddingMethod()
            super().__init__(*args, **kwargs)
            if self.tp_size != 1 or self.num_added_embeddings != 0:
                raise RuntimeError("Mistral SSD embedding requires TP=1 and no added vocabulary")
            self.ssd_loaded = False

        def weight_loader(self, param, loaded_weight):
            if not getattr(loaded_weight, "eclipse_mistral_ssd", False):
                raise RuntimeError(
                    "Mistral SSD input embedding loader did not omit the checkpoint tensor"
                )
            if param.numel() != 0:
                raise RuntimeError(
                    "Mistral SSD input embedding unexpectedly allocated a resident table"
                )
            self.ssd_loaded = True
            print(
                "ECLIPSE Mistral SSD input embedding verified: checkpoint tensor skipped, no resident table",
                flush=True,
            )

    # Replace only the references used to build the target/draft input embeddings.
    # ParallelLMHead remains the original vLLM class; the untied head stays resident.
    model.VocabParallelEmbedding = DiskEmbedding
    mtp.VocabParallelEmbedding = DiskEmbedding
    weight_utils.safe_open = omit_ssd_tensor(weight_utils.safe_open, reader, torch)
    print(
        "ECLIPSE Mistral SSD input embedding enabled: 1.5 GiB BF16 via read-only checkpoint rows",
        flush=True,
    )


def responses_messages(original):
    """Translate Responses parts after vLLM validation, just before mistral-common."""

    def as_chat_part(part):
        if isinstance(part, dict):
            kind = part.get("type")
            if kind in ("input_text", "output_text") and isinstance(part.get("text"), str):
                return {"type": "text", "text": part["text"]}
            url = part.get("image_url")
            if kind == "input_image" and isinstance(url, str) and url.startswith("data:image/"):
                return {"type": "image_url", "image_url": {"url": url}}
        return part

    def convert(messages):
        out = []
        for item in original(messages):
            content = item.get("content")
            # Mistral has one instruction role. Never promote user or tool data.
            if item.get("role") == "developer":
                item = {**item, "role": "system"}
            if isinstance(content, (list, tuple)):
                item = {**item, "content": [as_chat_part(p) for p in content]}
            out.append(item)
        return out

    return convert


if __name__ in ("__main__", "__mp_main__"):
    from vllm.entrypoints.cli.main import main
    from vllm.model_executor.model_loader import weight_utils
    from vllm.tokenizers import mistral

    weight_utils.safe_open = for_eclipse(weight_utils.safe_open)
    if os.environ.get("ECLIPSE_MISTRAL_SSD") == "1":
        configure_ssd_embedding(weight_utils)
    mistral._image_pil_parts_to_urls = responses_messages(mistral._image_pil_parts_to_urls)
    if __name__ == "__main__":
        sys.exit(main())
