#!/bin/sh
# Writes the declarations of MLIR's dialects again, for a new release, and the Rust and Python code
# that comes from them: the difference shows what changed. It needs `llvm-tblgen` of the same release,
# and the `mlir` folder of its source:
#     crates/forklift-declare/import.sh ~/llvm-project/mlir
set -eu
mlir=$1
cd "$(dirname "$0")/../.."
records=$(mktemp)
trap 'rm -f "$records"' EXIT

cargo build -q -p forklift-declare
while read -r dialect file crate; do
    [ -d "crates/$crate" ] || continue
    if [ "$dialect" = test ]; then
        # It is in two files that both define `TEST_Op`.
        dir=$mlir/test/lib/Dialect/Test
        { echo "include \"$file\""; sed '/^class TEST_Op</,/;$/d' "$dir/TestOpsSyntax.td"; } |
            llvm-tblgen --dump-json -I "$mlir/include" -I "$dir" - -o "$records"
    else
        llvm-tblgen --dump-json -I "$mlir/include" "$mlir/include/mlir/$file" -o "$records"
    fi
    out=crates/$crate/src/$dialect.toml
    target/debug/forklift-declare import "$dialect" "$records" > "$out.new"
    mv "$out.new" "$out"
    # The core has few operations and names them itself. No pass looks into those of `test`.
    case $crate in forklift-ir | forklift-test) continue ;; esac
    code=crates/$crate/src/ops.rs
    target/debug/forklift-declare rust "$out" > "$code.new"
    mv "$code.new" "$code"
    module=python/forklift/dialects/$dialect.py
    [ -f "$module" ] || continue
    target/debug/forklift-declare python "$out" "$module" > "$module.new"
    mv "$module.new" "$module"
done <<'LIST'
builtin IR/BuiltinOps.td forklift-ir
func Dialect/Func/IR/FuncOps.td forklift-func
cf Dialect/ControlFlow/IR/ControlFlowOps.td forklift-cf
arith Dialect/Arith/IR/ArithOps.td forklift-arith
scf Dialect/SCF/IR/SCFOps.td forklift-scf
ub Dialect/UB/IR/UBOps.td forklift-ub
memref Dialect/MemRef/IR/MemRefOps.td forklift-memref
llvm Dialect/LLVMIR/LLVMOps.td forklift-llvm
test TestOps.td forklift-test
LIST
