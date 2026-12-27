# Forklift

A forklift picks up a load and sets it down at another level, which is what this does with code.

Forklift reads, checks, changes and writes the text of [MLIR](https://mlir.llvm.org), in pure Rust and
from Python, without building or installing LLVM. It follows **LLVM 23.1.4**. It covers a part of
MLIR and is no replacement for the whole.

## Work on it

You need [uv](https://docs.astral.sh/uv/), [Rust](https://rustup.rs) and [pre-commit](https://pre-commit.com). Then:

```sh
pre-commit install
./check
```

[Apache-2.0 with LLVM exceptions](LICENSE). [NOTICE](NOTICE) names what came from elsewhere.
