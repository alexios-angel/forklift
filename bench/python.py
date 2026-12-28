#!/usr/bin/env python3
"""Times one program that is written against xDSL's API, with xDSL and with Forklift behind it.

They run in turns, each in a process of its own. This builds Forklift with all optimisations first:

    uv run --isolated --no-editable --with xdsl==0.79.0 bench/python.py
"""

import argparse
import importlib
import io
import json
import resource
import subprocess
import sys
import timeit
from collections.abc import Callable
from typing import Any

PACKAGES = ("xdsl", "forklift")


def text(ops: int) -> str:
    """A module of `test.op`s, each of which uses the two before it."""
    kind = "(i32, i32) -> i32"
    lines = [
        f'%v{n} = "test.op"(%v{n - 2}, %v{n - 1}) {{n = {n} : i64}} : {kind}' for n in range(2, ops)
    ]
    first = [f'%v{n} = "test.op"() : () -> i32' for n in range(2)]
    return "\n".join(['"builtin.module"() ({', *first, *lines, "}) : () -> ()", ""])


def load(package: str, name: str) -> Any:  # noqa: ANN401 - a module of either package
    """A module of the package."""
    return importlib.import_module(f"{package}.{name}")


def read(package: str, source: str) -> Any:  # noqa: ANN401
    """The module that a text holds."""
    context = load(package, "context").Context()
    context.load_dialect(load(package, "dialects.builtin").Builtin)
    context.load_dialect(load(package, "dialects.test").Test)
    return load(package, "parser").Parser(context, source).parse_module()


def steps(package: str, module: Any, ops: int) -> dict[str, Callable[[], object]]:  # noqa: ANN401
    """What the program does with a module, and with operations that it makes itself."""
    builtin, test = load(package, "dialects.builtin"), load(package, "dialects.test")
    arith = load(package, "dialects.arith")
    value = test.TestOp(result_types=[builtin.i32]).results[0]
    add = arith.AddiOp(value, value)

    def show() -> None:
        load(package, "printer").Printer(stream=io.StringIO()).print_op(module)

    def change() -> None:
        copy = module.clone()
        copy.body.block.first_op.attributes["changed"] = builtin.UnitAttr()

    def look() -> int:
        return sum(use.type == builtin.i32 for op in module.walk() for use in op.operands)

    return {
        "print": show,
        "copy a module, and change the copy": change,
        "walk, and look at each operand": look,
        "check": module.verify,
        "walk": lambda: sum(isinstance(op, test.TestOp) for op in module.walk()),
        "make an operation": lambda: [arith.AddiOp(value, value) for _ in range(ops)],
        "ask for an operand by its name": lambda: [add.lhs for _ in range(ops)],
    }


def measure(package: str, ops: int) -> dict[str, float]:
    """The nanoseconds that each step takes, and the bytes in memory, for each operation."""

    def seconds(work: Callable[[], object], runs: int) -> float:
        return min(timeit.repeat(work, "gc.enable()", number=1, repeat=runs))

    def memory() -> int:
        return resource.getrusage(resource.RUSAGE_SELF).ru_maxrss * 1024

    read(package, text(10))  # so that everything is imported
    source, modules, before = text(ops), [], memory()
    found = {"read": seconds(lambda: modules.append(read(package, source)), runs=1)}
    used = memory() - before
    for name, work in steps(package, modules[0], ops).items():
        found[name] = seconds(work, runs=3)
    return {name: time / ops * 1e9 for name, time in found.items()} | {"memory": used / ops}


def run(package: str, ops: int) -> dict[str, float]:
    """The same, from a process of its own."""
    command = [sys.executable, __file__, "--package", package, "--ops", str(ops)]
    return json.loads(subprocess.run(command, check=True, capture_output=True, text=True).stdout)


def main() -> None:
    """Runs the program with both packages and prints a table."""
    options = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    options.add_argument("--ops", type=int, default=20_000)
    options.add_argument("--rounds", type=int, default=3, help="how often each runs")
    options.add_argument("--package", choices=PACKAGES, help="print only what this one takes")
    args = options.parse_args()
    if args.package:
        print(json.dumps(measure(args.package, args.ops)))
        return
    rounds = [[run(package, args.ops) for package in PACKAGES] for _ in range(args.rounds)]
    print(f"| For each of {args.ops:,} operations | xDSL | Forklift | Times as good |")
    print("|---|---:|---:|---:|")
    for name in rounds[0][0]:
        theirs, ours = (min(found[name] for found in runs) for runs in zip(*rounds, strict=True))
        unit = "bytes" if name == "memory" else "ns"
        print(f"| {name} | {theirs:,.0f} {unit} | {ours:,.0f} {unit} | {theirs / ours:.1f} |")


if __name__ == "__main__":
    main()
