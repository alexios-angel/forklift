"""Writing things as text.

Rust writes operations, regions, types and attributes. `Printer` is xDSL's way to ask for that, and
to write the parameters of an attribute that is declared in Python.

The small helpers are adapted from xDSL (849fa62), `xdsl/printer.py` and
`xdsl/utils/base_printer.py`. See NOTICE.
"""

from __future__ import annotations

import re
import sys
from collections.abc import Callable, Generator, Iterable, Mapping, Sequence
from contextlib import AbstractContextManager, contextmanager
from io import StringIO
from typing import IO, TypeVar

from forklift import _native
from forklift.dialects.builtin import DYNAMIC_INDEX, FunctionType, StringAttr, UnitAttr, i1
from forklift.ir import (
    Attribute,
    Data,
    Operation,
    ParametrizedAttribute,
    SpacedOpaqueSyntaxAttribute,
    TypeAttribute,
)

__all__ = ["Printer"]

T = TypeVar("T")

_IDENTIFIER = re.compile(r"[a-zA-Z_][a-zA-Z0-9_$.]*")


def attribute_text(attr: Attribute) -> tuple[int | None, bool, str]:
    """Write an attribute whose class is declared in Python, for Rust.

    The number is that of the declaration, and the text what follows the name. Without a number the
    text is that of the whole attribute.
    """
    out = StringIO()
    printer = Printer(out)
    if isinstance(attr, SpacedOpaqueSyntaxAttribute):
        printer.print_string(" ")
    if isinstance(attr, Data):
        attr.print_parameter(printer)
    elif isinstance(attr, ParametrizedAttribute):
        attr.print_parameters(printer)
    return attr._declaration(), isinstance(attr, TypeAttribute), out.getvalue()


class Printer:
    """Writes to a stream, or to the terminal without one."""

    def __init__(
        self,
        stream: IO[str] | None = None,
        print_generic_format: bool = False,
        print_debuginfo: bool = False,
        *,
        indent_num_spaces: int = 2,
    ) -> None:
        """Say where to write and how.

        With `print_generic_format`, operations are written without the syntax of their own. With
        `print_debuginfo`, their locations are written too.
        """
        self.stream = stream
        self.print_generic_format = print_generic_format
        self.print_debuginfo = print_debuginfo
        self._indent = 0
        self._indent_num_spaces = indent_num_spaces
        self._style = _native.Style(generic=print_generic_format, locations=print_debuginfo)

    # ---- Text -----------------------------------------------------------------------------------

    def print_string(self, text: str) -> None:
        """Write a text as it is."""
        print(text, end="", file=self.stream or sys.stdout)

    def print_newline(self) -> None:
        """Begin a new line, as far in as the text is now."""
        self.print_string("\n" + " " * (self._indent * self._indent_num_spaces))

    @contextmanager
    def indented(self, amount: int = 1) -> Generator[None]:
        """Begin the lines written meanwhile further in."""
        self._indent += amount
        try:
            yield
        finally:
            self._indent -= amount

    @contextmanager
    def delimited(self, start: str, end: str) -> Generator[None]:
        """Write something before and after what is written meanwhile."""
        self.print_string(start)
        yield
        self.print_string(end)

    def in_angle_brackets(self) -> AbstractContextManager[None]:
        """Write `<...>` around what is written meanwhile."""
        return self.delimited("<", ">")

    def in_square_brackets(self) -> AbstractContextManager[None]:
        """Write `[...]` around what is written meanwhile."""
        return self.delimited("[", "]")

    def in_parens(self) -> AbstractContextManager[None]:
        """Write `(...)` around what is written meanwhile."""
        return self.delimited("(", ")")

    def in_braces(self) -> AbstractContextManager[None]:
        """Write `{...}` around what is written meanwhile."""
        return self.delimited("{", "}")

    def print_list(
        self,
        elems: Iterable[T],
        print_fn: Callable[[T], object],
        delimiter: str = ", ",
    ) -> None:
        """Write each element with a function, and something between them."""
        for index, elem in enumerate(elems):
            if index:
                self.print_string(delimiter)
            print_fn(elem)

    def print_string_literal(self, string: str) -> None:
        """Write a text in quotes."""
        self.print_bytes_literal(string.encode())

    def print_bytes_literal(self, bytestring: bytes) -> None:
        """Write bytes as a text in quotes."""
        shown = (
            "\\\\"
            if byte == ord("\\")
            else chr(byte)
            if 0x20 <= byte <= 0x7E and byte != ord('"')
            else f"\\{byte:02X}"
            for byte in bytestring
        )
        self.print_string(f'"{"".join(shown)}"')

    def print_identifier_or_string_literal(self, string: str | StringAttr) -> None:
        """Write a name, in quotes if it isn't one that a text can have without them."""
        text = string.data if isinstance(string, StringAttr) else string
        if _IDENTIFIER.fullmatch(text):
            self.print_string(text)
        else:
            self.print_string_literal(text)

    def print_symbol_name(self, sym_name: str | StringAttr) -> None:
        """Write `@name`."""
        self.print_string("@")
        self.print_identifier_or_string_literal(sym_name)

    def print_int(self, value: int, type: Attribute | None = None) -> None:
        """Write an integer. One of type `i1` is `true` or `false`."""
        self.print_string(("true" if value else "false") if type == i1 else f"{value:d}")

    def print_dimension_list(self, dims: Sequence[int]) -> None:
        """Write the sizes of a shape, as in `4x?x2`."""
        self.print_string("x".join("?" if dim == DYNAMIC_INDEX else str(dim) for dim in dims))

    # ---- What Rust writes -----------------------------------------------------------------------

    def print_op(self, op: Operation) -> None:
        """Write an operation with all in it."""
        self.print_string(op._text(self._style))

    def print_attribute(self, attribute: Attribute) -> None:
        """Write a type or an attribute."""
        self.print_string(str(attribute))

    def print_paramattr_parameters(
        self, params: Sequence[Attribute], always_print_brackets: bool = False
    ) -> None:
        """Write `<a, b>`, and nothing for no parameters."""
        if params or always_print_brackets:
            with self.in_angle_brackets():
                self.print_list(params, self.print_attribute)

    def print_attr_dict(self, attr_dict: Mapping[str, Attribute]) -> None:
        """Write `{name = attribute}`."""

        def print_entry(entry: tuple[str, Attribute]) -> None:
            name, attr = entry
            self.print_identifier_or_string_literal(name)
            if not isinstance(attr, UnitAttr):
                self.print_string(" = ")
                self.print_attribute(attr)

        with self.in_braces():
            self.print_list(attr_dict.items(), print_entry)

    def print_op_attributes(
        self,
        attributes: Mapping[str, Attribute],
        *,
        reserved_attr_names: Iterable[str] = (),
        print_keyword: bool = False,
    ) -> bool:
        """Write the attributes of an operation except for some. Tell whether any were left."""
        left = {k: v for k, v in attributes.items() if k not in set(reserved_attr_names)}
        if left:
            self.print_string(" attributes " if print_keyword else " ")
            self.print_attr_dict(left)
        return bool(left)

    def print_function_type(
        self, input_types: Iterable[Attribute], output_types: Iterable[Attribute]
    ) -> None:
        """Write `(a, b) -> c`."""
        self.print_attribute(FunctionType.from_lists(tuple(input_types), tuple(output_types)))
