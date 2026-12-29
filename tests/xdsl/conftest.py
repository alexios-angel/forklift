"""Runs xDSL's own tests against Forklift: `pytest tests/xdsl`.

The files are as xDSL has them. A test that says `import xdsl.ir` gets `forklift.ir`. The tests that
can't pass are listed in `not-passing.txt`, each with its reason, and have to fail: one that passes
has no business there.

What the tests see is dressed in two ways. Forklift writes `module` where xDSL writes
`builtin.module`, and says beside each block where control comes from. Neither is what a test is
about, so the text of an operation is given to the tests as xDSL would write it.
"""

import importlib
import re
import sys
from collections import Counter
from importlib.abc import Loader, MetaPathFinder
from importlib.machinery import ModuleSpec
from pathlib import Path
from types import ModuleType

import pytest

HERE = Path(__file__).parent
KINDS = ("passed", "failed", "differs", "not covered")


# The marks that xDSL's lexer knows. A test file makes tests from them while it is imported.
MARKS = ("->", "...", "{-#", "#-}", *":,=>{([<-+?/})]*|")


class Hollow(type):
    """The type of a class that isn't there. Whatever it is asked for is only a name."""

    def __getattr__(cls, name):
        if name.startswith("_"):
            raise AttributeError(name)
        return name


class NotThere(Loader):
    """Makes a module that Forklift doesn't have. Any name in it is a class of its own."""

    def create_module(self, spec):
        module = ModuleType(spec.name)
        module.__getattr__ = lambda name: Hollow(name, (), {})
        if spec.name == "xdsl.utils.mlir_lexer":
            module.KIND_BY_PUNCTUATION_SPELLING = {mark: mark for mark in MARKS}
        return module

    def exec_module(self, module):
        """There is nothing to run."""


class StandIn(MetaPathFinder, Loader):
    """Finds `forklift.x` where `xdsl.x` is asked for."""

    def find_spec(self, fullname, path=None, target=None):
        if fullname.split(".")[0] != "xdsl":
            return None
        name = "forklift" + fullname[len("xdsl") :]
        try:
            module = importlib.import_module(name)
        except ModuleNotFoundError as error:
            if not name.startswith(error.name):
                raise
            return ModuleSpec(fullname, NotThere(), is_package=True)
        spec = ModuleSpec(fullname, self, is_package=hasattr(module, "__path__"))
        spec.loader_state = module, module.__spec__, module.__loader__
        return spec

    def create_module(self, spec):
        """Give the module itself, so that both names stand for the same classes."""
        self.found = spec.loader_state
        return self.found[0]

    def exec_module(self, module):
        """Leave it as it was."""
        _, module.__spec__, module.__loader__ = self.found


def dress(text):
    """Write a program as xDSL would."""
    text = re.sub(r"  // (no predecessors|pred: .*|\d+ preds: .*)$", "", text, flags=re.MULTILINE)
    return re.sub(r"^(\s*)module\b", r"\1builtin.module", text, flags=re.MULTILINE)


def dress_programs():
    from forklift.ir import Block, Operation, Region

    def dressed(write):
        return lambda *args: dress(write(*args))

    for cls in (Operation, Block, Region):
        cls._text = dressed(cls._text)


def drop_empty_diagnostics():
    """Let a printer be made with a `Diagnostic`, as many tests do that then say nothing in it."""
    from forklift.printer import Printer

    make = Printer.__init__
    Printer.__init__ = lambda self, *args, diagnostic=None, **options: make(self, *args, **options)


def add_missing_names():
    """Let files be imported that name what Forklift doesn't have. A test that uses it fails."""
    for module, names in {
        "ir": ("EnumAttribute", "EnumType"),
        "parser": ("ForwardDeclaredValue",),
        "printer": ("SSANameState",),
    }.items():
        module = importlib.import_module(f"forklift.{module}")
        for name in names:
            if not hasattr(module, name):
                setattr(module, name, type(name, (), {}))


dress_programs()
drop_empty_diagnostics()
add_missing_names()
sys.meta_path.insert(0, StandIn())


def reasons():
    """The tests that can't pass, and why. A name without `[...]` stands for all its cases."""
    listed, reason = {}, ""
    for line in filter(None, (HERE / "not-passing.txt").read_text(encoding="utf-8").splitlines()):
        if line.startswith("# "):
            reason = line.removeprefix("# ")
            assert reason.split(": ")[0] in KINDS[2:], line
        else:
            listed[line] = reason
    return listed


def pytest_addoption(parser):
    parser.addoption("--table", action="store_true", help="count the tests for each file")


def pytest_collection_modifyitems(config, items):
    listed, seen = reasons(), set()
    for item in items:
        name = item.nodeid.removeprefix("tests/xdsl/")
        for entry in (name, name.split("[")[0]):
            if entry in listed:
                seen.add(entry)
                item.add_marker(pytest.mark.xfail(reason=listed[entry], strict=True))
    files = {item.nodeid.removeprefix("tests/xdsl/").split("::")[0] for item in items}
    unknown = {entry for entry in listed if entry.split("::")[0] in files} - seen
    if unknown and not config.option.keyword and not any("::" in arg for arg in config.args):
        raise pytest.UsageError(f"not-passing.txt lists tests that aren't there: {sorted(unknown)}")


def pytest_terminal_summary(terminalreporter, config):
    if not config.option.table:
        return
    count = Counter()
    outcomes = {"passed": "passed", "failed": "failed", "error": "failed", "xfailed": None}
    for outcome, kind in outcomes.items():
        for report in terminalreporter.stats.get(outcome, []):
            file = report.nodeid.removeprefix("tests/xdsl/").split("::")[0].removesuffix(".py")
            count[file, kind or report.wasxfail.split(": ")[0]] += 1
    row = "{:<40}" + "{:>13}" * len(KINDS)
    terminalreporter.write_line(row.format("xDSL's tests", *KINDS))
    for file in sorted({file for file, _ in count}):
        terminalreporter.write_line(row.format(file, *(count[file, kind] for kind in KINDS)))
    total = (sum(n for (_, kind), n in count.items() if kind == want) for want in KINDS)
    terminalreporter.write_line(row.format("total", *total))
