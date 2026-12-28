"""MLIR without LLVM: read, change and write modules from Python.

The API is that of xDSL, with `forklift` for `xdsl` in the imports. The work is done in Rust.
"""

from forklift.dialects.builtin import ModuleOp as Module
from forklift.ir import ErasedError
from forklift.utils.exceptions import ParseError, VerifyException

__all__ = ["ErasedError", "Module", "ParseError", "VerifyException"]
