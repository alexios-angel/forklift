# Forklift

A forklift picks up a load and sets it down at another level, which is what this does with code.

Forklift reads, checks, changes and writes the text of [MLIR](https://mlir.llvm.org), in pure Rust and
from Python, without building or installing LLVM. It follows **LLVM 23.1.4**. It covers a part of
MLIR and is no replacement for the whole.

## The command

| Command | Does what this tool of LLVM does |
|---|---|
| `forklift opt FILE` | `mlir-opt`: reads, checks and prints a module |
| `forklift lit PATH...` | `lit`: runs the commands in test files. Its settings are in `lit.toml` files |
| `forklift filecheck CHECKS` | `FileCheck`: compares a text with the patterns in a file |
| `forklift not COMMAND` | `not`: succeeds if a command fails |
| `forklift split-file FILE FOLDER` | `split-file`: writes the parts of a file to files |

## From Python

The API is that of [xDSL](https://xdsl.dev), so code moves over by writing `forklift` for `xdsl` in its
imports. The work is done in Rust.

```python
from forklift import Module
from forklift.dialects.builtin import IntegerAttr, i64
from forklift.dialects.test import TestOp
from forklift.rewriter import InsertPoint, Rewriter

module = Module.from_text('%0 = "test.op"() {n = 1 : i64} : () -> i32')
for op in module.walk():
    if "n" in op.attributes:
        op.attributes["n"] = IntegerAttr(2, i64)
        Rewriter.insert_op(TestOp(operands=op.results), InsertPoint.after(op))
module.verify()
print(module)
```

```mlir
module {
  %0 = "test.op"() {n = 2 : i64} : () -> i32
  "test.op"(%0) : (i32) -> ()
}
```

What differs from xDSL:

- The text is what `mlir-opt` prints, and errors use MLIR's words. They have a file, line and column.
- Python holds handles to what is in Rust. Using one after the thing was erased raises `ErasedError`.
- `Module.from_file` and `Module.from_text` read a module in one step.
- A module can change while it is walked: the operation that the loop has can be moved, replaced or
  erased. Erasing the one that comes next raises `ErasedError`.
- An operation declared in Python can't have a syntax of its own yet.

## How much of MLIR works

The measure is MLIR's own test files, which are in `tests/mlir` as LLVM has them. `./progress` runs
them and counts, for each folder, those that pass, fail and aren't covered.
[not-covered.txt](tests/mlir/not-covered.txt) gives the reason for each file of the last kind.

## Work on it

You need [uv](https://docs.astral.sh/uv/), [Rust](https://rustup.rs) and [pre-commit](https://pre-commit.com). Then:

```sh
pre-commit install
./check
```

[Apache-2.0 with LLVM exceptions](LICENSE). [NOTICE](NOTICE) names what came from elsewhere.
