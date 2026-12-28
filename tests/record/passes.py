#!/usr/bin/env -S uv run --script
# /// script
# requires-python = ">=3.12"
# ///
"""Records what the real mlir-opt makes of functions with one pass at a time.

The functions are those in MLIR's own test files that use only dialects that Forklift has. Each goes
through a pass on its own. Run it from the top folder of the repository, after
`podman build --memory=2g -t forklift-llvm:23.1.4 tests/record`.
"""

import re
import shutil
import subprocess
from pathlib import Path

IMAGE = "forklift-llvm:23.1.4"
SOURCES = ["Dialect/Arith", "Dialect/Builtin", "Dialect/ControlFlow", "Dialect/Func"]
SOURCES += ["Dialect/SCF", "Dialect/UB", "IR", "Transforms"]
COVERED = {"arith", "builtin", "cf", "func", "scf", "ub"}
PASSES = ["canonicalize", "control-flow-sink", "cse", "loop-invariant-code-motion", "trivial-dce"]
MARK = "// -----\n"
SAME = "// the same\n"
FOLDER = Path("tests/passes")


def in_container(script: str) -> str:
    """Runs a shell script beside the real tool, in the folder for the results."""
    podman = ["podman", "run", "--rm", "--memory=1g", "--network=none", "--user=root"]
    mount = ["--log-driver=none", "-v", f"./{FOLDER}:/passes", "-w", "/passes"]
    command = [*podman, *mount, IMAGE, "sh", "-ec", script]
    return subprocess.run(command, stdout=subprocess.PIPE, text=True, check=True).stdout


def run_all(source: str, runs: dict[str, str]) -> None:
    """Runs the real tool over each file of a folder. Each run has a folder and an option.

    A function with a mistake in it comes out empty.
    """
    tool = "mlir-opt --split-input-file --allow-unregistered-dialect"
    lines = [f"{tool} {option} $f > ../{to}/$f 2> /dev/null || true" for to, option in runs.items()]
    in_container(f"cd {source}\nfor f in *; do\n" + "\n".join(lines) + "\ndone")


def functions(text: str) -> list[str]:
    """Each function with a body, with the aliases and declarations that stand beside it."""
    found = []
    for part in re.split(r"^// -----.*$", text, flags=re.M):
        aliases = re.findall(r"^[#!][\w.]+ = .*$", part, flags=re.M)
        declared = re.findall(r"^func\.func private .*\)(?: -> .*)?$", part, flags=re.M)
        beside = "\n".join(aliases + declared)
        bodies = re.findall(r"^func\.func (?!private).*?^\}", part, flags=re.M | re.S)
        found += [f"{beside}\n{body}\n" for body in bodies]
    return found


def collect(path: Path) -> None:
    """Writes the functions of a file to a folder where all have the same place."""
    if found := functions(path.read_text(errors="replace")):
        name = "-".join(path.relative_to("tests/mlir").parts)
        (FOLDER / "all" / name).write_text(MARK.join(found))


def keep_covered(name: str, others: re.Pattern[str]) -> int:
    """Leaves only functions without other dialects in a file, and gives their number."""
    plain, generic = (FOLDER / folder / name for folder in ("plain", "generic"))
    pairs = zip(plain.read_text().split(MARK), generic.read_text().split(MARK), strict=True)
    kept = list(dict.fromkeys(p for p, g in pairs if p.strip() and not others.search(g)))
    if kept:
        (FOLDER / "input" / name).write_text(MARK.join(kept))
    return len(kept)


def shorten(result: Path) -> None:
    """Leaves only a mark for each function that the pass didn't change."""
    before = (FOLDER / "input" / result.name).read_text().split(MARK)
    after = result.read_text().split(MARK)
    pairs = zip(before, after, strict=True)
    result.write_text(MARK.join(SAME if one == other else other for one, other in pairs))


def main() -> None:
    shutil.rmtree(FOLDER, ignore_errors=True)
    for folder in ["all", "plain", "generic", "input", *PASSES]:
        (FOLDER / folder).mkdir(parents=True)
    for source in SOURCES:
        for path in Path("tests/mlir", source).rglob("*.mlir"):
            collect(path)
    run_all("all", {"plain": "", "generic": "--mlir-print-op-generic"})
    listed = in_container("mlir-opt --show-dialects").removeprefix("Available Dialects: ")
    others = {name.strip() for name in listed.split(",")} - COVERED
    used = re.compile(rf"(?<![\w.%@])(?:{'|'.join(sorted(others))})\.")
    count = sum(keep_covered(path.name, used) for path in (FOLDER / "all").iterdir())
    run_all("input", {name: f"--{name}" for name in PASSES})
    for name in PASSES:
        for result in (FOLDER / name).iterdir():
            shorten(result)
    for folder in ["all", "plain", "generic"]:
        shutil.rmtree(FOLDER / folder)
    print(f"{count} functions")


main()
