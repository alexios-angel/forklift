#!/usr/bin/env -S uv run --script
# /// script
# requires-python = ">=3.11"
# dependencies = []
# ///
"""Times `forklift opt` beside the real `mlir-opt`: reading, checking and printing one large module.

Both get the same text, in turns, and have to print the same. Build Forklift first:

    cargo build --release -p forklift-cli
    bench/opt.py
"""

import argparse
import hashlib
import os
import subprocess
import tempfile
import time
from pathlib import Path

FORKLIFT = Path(__file__).parent.parent / "target/release/forklift"
# One function has 25 operations: some with a syntax of their own, and some of an unknown dialect.
STEP = """\
  %a{n} = "my.add"({last}, %y) {{overflow = "wrap"}} : (i32, i32) -> i32
  %b{n} = "my.mul"(%a{n}, %x) : (i32, i32) -> i32
  %c{n} = "my.less"(%a{n}, %b{n}) {{kind = {n} : i64}} : (i32, i32) -> i1
  cf.cond_br %c{n}, ^next{n}(%a{n} : i32), ^next{n}(%b{n} : i32)
^next{n}(%d{n}: i32):
"""


def module(functions: int) -> str:
    """The text of a module with this many functions."""
    out = []
    for number in range(functions):
        out.append(f"func.func @f{number}(%x: i32, %y: i32) -> i32 {{\n")
        lasts = ["%x", *(f"%d{n}" for n in range(6))]
        out += [STEP.format(n=n, last=lasts[n]) for n in range(6)]
        out.append(f"  return {lasts[-1]} : i32\n}}\n")
    return "".join(out)


def run(command: list[str]) -> tuple[float, float, bytes]:
    """The seconds that a command takes, its most memory in MB, and a checksum of what it prints."""
    with tempfile.TemporaryFile() as output:
        start = time.perf_counter()
        process = subprocess.Popen(command, stdout=output)
        _, status, used = os.wait4(process.pid, 0)
        seconds = time.perf_counter() - start
        if status:
            raise SystemExit(f"{command[0]} failed")
        output.seek(0)
        return seconds, used.ru_maxrss / 1024, hashlib.file_digest(output, "sha256").digest()


def main() -> None:
    """Runs both programs and prints a table."""
    options = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    options.add_argument("--functions", type=int, default=10_000)
    options.add_argument("--rounds", type=int, default=5, help="how often each runs")
    options.add_argument("--mlir-opt", default="mlir-opt", help="the real one")
    args = options.parse_args()
    unknown = "--allow-unregistered-dialect"
    commands = {
        "`mlir-opt`": [args.mlir_opt, unknown],
        "`mlir-opt`, one thread": [args.mlir_opt, unknown, "--mlir-disable-threading"],
        "`forklift opt`, one thread": [str(FORKLIFT), "opt", unknown],
    }
    text = module(args.functions)
    with tempfile.NamedTemporaryFile("w", suffix=".mlir") as file:
        file.write(text)
        file.flush()
        turns = [
            [run([*command, file.name]) for command in commands.values()]
            for _ in range(args.rounds)
        ]
    if len({output for turn in turns for *_, output in turn}) > 1:
        raise SystemExit("The outputs are different.")
    print(f"{25 * args.functions + 1:,} operations, {len(text) / 1e6:.0f} MB of text.")
    print("The outputs are the same.\n\n| | Time | Peak memory |\n|---|---:|---:|")
    for name, runs in zip(commands, zip(*turns, strict=True), strict=True):
        memory = max(run[1] for run in runs)
        print(f"| {name} | {min(runs)[0]:.2f} s | {memory:.0f} MB |")


if __name__ == "__main__":
    main()
