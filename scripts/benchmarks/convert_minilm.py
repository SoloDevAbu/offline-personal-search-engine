"""Developer-only deterministic weight conversion. No network, pickle or package code.
Input is @lat.md/embed-minilm-fp16 0.1.1 from npm. Run from the workspace with NumPy.
"""
import hashlib
import json
from pathlib import Path
import struct
import sys
import tarfile

import numpy as np

archive = Path(sys.argv[1]).read_bytes()
if hashlib.sha256(archive).hexdigest() != "3a72901e5442be668701b468c764f83a27ca6af8a04b4ea85635d522e462f127":
    raise ValueError("Wrong checkpoint archive")
import io
with tarfile.open(fileobj=io.BytesIO(archive)) as t:
    data = t.extractfile("package/model/model.fp16.safetensors").read()
    vocab = json.load(t.extractfile("package/model/tokenizer.json"))["model"]["vocab"]
n, = struct.unpack("<Q", data[:8])
tensors = json.loads(data[8:8+n])
out = Path("src-tauri/minilm.q8")
with out.open("wb") as f:
    def read(name):
        t = tensors[name]
        assert t["dtype"] == "F16"
        start,end = t["data_offsets"]
        return np.frombuffer(data[8+n+start:8+n+end], "<f2").reshape(t["shape"]).astype("<f4")

    def floats(value):
        f.write(value.astype("<f4").tobytes())

    def matrix(name):
        w = read(name+".weight")
        scale = np.max(abs(w),axis=1) / np.float32(127)
        floats(scale)
        f.write(np.rint(w/np.where(scale>0,scale,1)[:,None]).astype("i1").tobytes())

    def norm(name):
        floats(read(name+".weight"))
        floats(read(name+".bias"))

    matrix("embeddings.word_embeddings")
    floats(read("embeddings.position_embeddings.weight")[:256]+read("embeddings.token_type_embeddings.weight")[0])
    norm("embeddings.LayerNorm")
    for layer in range(6):
        prefix = f"encoder.layer.{layer}."
        for field in ["attention.self.query","attention.self.key","attention.self.value",
                      "attention.output.dense","intermediate.dense","output.dense"]:
            matrix(prefix+field)
            floats(read(prefix+field+".bias"))
            if field.endswith("output.dense"):
                norm(prefix+field.removesuffix("dense")+"LayerNorm")
    assert sorted(vocab.values()) == list(range(30522))
    f.write("\n".join(sorted(vocab,key=vocab.get)).encode())
print(out.stat().st_size,hashlib.sha256(out.read_bytes()).hexdigest())
