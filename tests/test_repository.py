"""Checks of the repository itself: the test files that come from others, and the crates."""

import hashlib
import json
import re
import subprocess
from pathlib import Path

import pytest

TESTS = Path(__file__).parent
OURS = {"lit.toml", "not-covered.txt", "failing.txt", "conftest.py", "not-passing.txt"}
# What a file may need for it not to be covered: these dialects of MLIR come later, and those for
# GPUs and other hardware never.
LATER = {
    *("acc", "affine", "async", "bufferization", "complex", "dlti", "emitc", "index", "linalg"),
    *("math", "mpi", "omp", "ptr", "quant", "shape", "shard", "tensor", "tosa", "transform"),
    *("vector", "wasmssa"),
}
NEVER = {
    *("amdgpu", "amx", "arm_neon", "arm_sme", "arm_sve", "gpu", "nvgpu", "nvvm"),
    *("rocdl", "spirv", "vcix", "x86", "x86vector", "xegpu", "xevm"),
}
REASONS = {"later stage": LATER, "never covered": NEVER}
# Crates that build or find C libraries.
FOR_C = {"bindgen", "cc", "cmake", "pkg-config", "vcpkg"}


@pytest.mark.parametrize(
    ("sums", "folders"), [("llvm-files.sha256", ("mlir", "llvm")), ("xdsl-files.sha256", ("xdsl",))]
)
def test_files_of_others_are_unchanged(sums, folders):
    lines = (TESTS / sums).read_text(encoding="utf-8").splitlines()
    expected = {path: digest for digest, path in (line.split("  ") for line in lines)}
    files = [file for folder in folders for file in (TESTS / folder).rglob("*") if file.is_file()]
    found = {
        str(file.relative_to(TESTS)): hashlib.sha256(file.read_bytes()).hexdigest()
        for file in files
        if file.name not in OURS and file.suffix != ".pyc"
    }
    assert found == expected


def test_reasons_for_files_that_are_not_covered():
    for line in (TESTS / "mlir/not-covered.txt").read_text(encoding="utf-8").splitlines():
        path, reason, needs = line.split(": ")
        names = re.sub(" dialects?$", "", needs).split(", ")
        text = (TESTS / "mlir" / path).read_text(encoding="utf-8")
        for name in names:
            assert name in REASONS[reason], line
            short = "spv|spirv" if name == "spirv" else name
            assert re.search(rf"\b({short})\.", text), line


def test_no_crate_builds_or_links_c():
    command = ["cargo", "metadata", "--format-version=1", "--locked", "--offline"]
    output = subprocess.run(command, check=True, capture_output=True, text=True).stdout
    metadata = json.loads(output)
    packages = {package["id"]: package for package in metadata["packages"]}
    needs = {node["id"]: node["dependencies"] for node in metadata["resolve"]["nodes"]}
    # The Python crate alone may use what the bindings to Python need.
    members = metadata["workspace_members"]
    todo = [member for member in members if packages[member]["name"] != "forklift-python"]
    seen = set()
    while todo:
        package = todo.pop()
        if package not in seen:
            seen.add(package)
            todo += needs[package]
    assert len(seen) > len(members)
    for package in (packages[identity] for identity in seen):
        assert package["links"] is None, package["name"]
        assert package["name"] not in FOR_C
