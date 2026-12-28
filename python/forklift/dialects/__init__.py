"""The dialects of the package, with a module for each."""

from collections.abc import Callable
from functools import partial
from importlib import import_module

from forklift.ir import Dialect, Operation

__all__ = ["class_of_operation", "get_all_dialects"]

_NAMES = ("builtin", "test")


def get_all_dialects() -> dict[str, Callable[[], Dialect]]:
    """Give a way to load each dialect, by its name."""
    return {name: partial(_load, name) for name in _NAMES}


def _load(name: str) -> Dialect:
    module = import_module(f"forklift.dialects.{name}")
    return next(it for it in vars(module).values() if isinstance(it, Dialect) and it.name == name)


def class_of_operation(name: str) -> type[Operation]:
    """Give the class for a kind of operation that Rust declares. Rust asks this once for each."""
    dialect, _ = Dialect.split_name(name)
    cls = next(cls for cls in _load(dialect).operations if cls.name == name)
    cls._kind()
    return cls
