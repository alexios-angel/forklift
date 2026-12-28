"""The dialects of the package, with a module for each."""

from collections.abc import Callable
from functools import partial
from importlib import import_module

from forklift.ir import Attribute, Dialect, Operation, TypeAttribute

__all__ = ["class_of_attribute", "class_of_operation", "get_all_dialects"]

_NAMES = ("arith", "builtin", "cf", "func", "scf", "test", "ub")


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


def class_of_attribute(name: str, is_type: bool) -> type[Attribute] | None:
    """Give the class for a type or attribute that Rust declares, if there is one."""
    dialect, _ = Dialect.split_name(name)
    if dialect not in _NAMES:
        return None
    for cls in _load(dialect).attributes:
        if cls.name == name and issubclass(cls, TypeAttribute) == is_type:
            cls._declaration()
            return cls
    return None
