"""Writing things as text.

Rust writes operations, regions, types and attributes. `Printer` is xDSL's way to ask for that, and
to write the syntax of an operation or attribute that is declared in Python.

The names of values and blocks and the small helpers are adapted from xDSL (849fa62),
`xdsl/printer.py` and `xdsl/utils/base_printer.py`. See NOTICE.
"""

from __future__ import annotations

import re
import sys
from collections import defaultdict
from collections.abc import Callable, Generator, Iterable, Mapping, Sequence
from contextlib import AbstractContextManager, contextmanager
from dataclasses import dataclass, field
from io import StringIO
from typing import IO, TypeVar, cast

from forklift import _native
from forklift.dialects.builtin import (
    DYNAMIC_INDEX,
    AnyFloat,
    ComplexType,
    FloatAttr,
    FunctionType,
    IntegerType,
    StringAttr,
    UnitAttr,
    i1,
)
from forklift.ir import (
    Attribute,
    Block,
    BlockArgument,
    Data,
    Operation,
    ParametrizedAttribute,
    Region,
    SpacedOpaqueSyntaxAttribute,
    SSAValue,
    TypeAttribute,
    TypedAttribute,
)

__all__ = ["Printer", "SSANameState"]

T = TypeVar("T")
K = TypeVar("K")
V = TypeVar("V")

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


def write_operation(op: Operation, writer: _native.Writer) -> None:
    """Let the class of an operation write what follows the name, for Rust."""
    op.print(Printer._through(writer))


@dataclass
class _NameAllocator:
    """Gives each hint a name that nothing else has."""

    default_prefix: str
    used_spellings: set[str] = field(default_factory=set)
    next_index: dict[str, int] = field(default_factory=dict)

    def copy(self) -> _NameAllocator:
        return _NameAllocator(
            self.default_prefix, self.used_spellings.copy(), self.next_index.copy()
        )

    def _format(self, hint: str, index: int) -> str:
        if not hint:
            return f"{self.default_prefix}{index}"
        return f"{hint}_{index}" if index else hint

    def allocate(self, hint: str) -> str:
        index = self.next_index.get(hint, 0)
        while (spelling := self._format(hint, index)) in self.used_spellings:
            index += 1
        self.used_spellings.add(spelling)
        self.next_index[hint] = index + 1
        return spelling


class SSANameState:
    """The names that values and blocks have in a text that is written piece by piece.

    They are without the `%` or `^`. A name comes from the hint, and stays the same once given.
    """

    def __init__(self) -> None:
        """Begin without names."""
        self._names: dict[SSAValue | Block, str] = {}
        # The names inside an isolated operation aren't those of anything around it.
        self._scopes = [_NameAllocator("")]
        self._block_names: dict[Region | None, _NameAllocator] = defaultdict(
            lambda: _NameAllocator("bb")
        )

    def __bool__(self) -> bool:
        """Tell whether anything has a name."""
        return bool(self._names)

    def get_ssa_value_name_spelling(self, value: SSAValue) -> str:
        """Give the name of a value. Those without a hint are numbered as they come."""
        if value not in self._names:
            self._names[value] = self._scopes[-1].allocate(value.name_hint)
        return self._names[value]

    def get_block_name_spelling(self, block: Block) -> str:
        """Give the name of a block. All blocks of a region get theirs at once, in order."""
        if block not in self._names:
            if block.parent is None:
                self._names[block] = self._block_names[None].allocate(block.name_hint)
            else:
                self._name_blocks(block.parent)
        return self._names[block]

    def _name_blocks(self, region: Region) -> None:
        names = self._block_names[region]
        for block in region.blocks:
            self._names[block] = names.allocate(block.name_hint)
            if block.name_hint:
                names.allocate("")  # The block counts, so the next one has a higher number.

    def get_name_spelling(self, thing: SSAValue | Block) -> str:
        """Give the name of a value or a block."""
        if isinstance(thing, Block):
            return self.get_block_name_spelling(thing)
        return self.get_ssa_value_name_spelling(thing)

    def enter_scope(self) -> None:
        """Begin an isolated operation. The names around it are kept free."""
        self._scopes.append(self._scopes[-1].copy())

    def exit_scope(self) -> None:
        """End it, so that the next one can use the same names."""
        self._scopes.pop()


class Printer:
    """Writes to a stream, or to the terminal without one."""

    _writer: _native.Writer | None = None
    """What writes instead, while Rust lets a class write its part of a text."""

    def __init__(
        self,
        stream: IO[str] | None = None,
        print_generic_format: bool = False,
        print_properties_as_attributes: bool = False,
        print_debuginfo: bool = False,
        *,
        indent_num_spaces: int = 2,
    ) -> None:
        """Say where to write and how.

        With `print_generic_format`, operations are written without the syntax of their own, and
        with `print_properties_as_attributes` as in the time before there were properties. With
        `print_debuginfo`, their locations are written too.
        """
        self.stream = stream or sys.stdout
        self.print_generic_format = print_generic_format
        self.print_properties_as_attributes = print_properties_as_attributes
        self.print_debuginfo = print_debuginfo
        self.indent_num_spaces = indent_num_spaces
        self.ssa_name_state = SSANameState()
        self._indent = 0

    @staticmethod
    def _through(writer: _native.Writer) -> Printer:
        """Write through what Rust lends."""
        printer = Printer()
        printer._writer = writer
        return printer

    @property
    def _style(self) -> _native.Style:
        return _native.Style(
            generic=self.print_generic_format or self.print_properties_as_attributes,
            locations=self.print_debuginfo,
            properties_as_attributes=self.print_properties_as_attributes,
        )

    # ---- Text -----------------------------------------------------------------------------------

    def print_string(self, text: str, *, indent: int | None = None) -> None:
        """Write a text. Its lines after the first begin as far in as the text is now.

        With `indent`, they begin so many levels further in, and not at all further in for 0.
        """
        first, *others = text.split("\n")
        self._write(first)
        for line in others:
            self._print_new_line(indent)
            self._write(line)

    def _write(self, text: str) -> None:
        if self._writer is not None:
            self._writer.text(text)
        else:
            self.stream.write(text)

    def _print_new_line(self, indent: int | None = None) -> None:
        """Begin a new line, as far in as the text is now."""
        if self._writer is not None and indent is None:
            self._writer.new_line()
        else:
            levels = self._indent if indent is None else indent
            self._write("\n" + " " * (levels * self.indent_num_spaces))

    @contextmanager
    def indented(self, amount: int = 1) -> Generator[None]:
        """Begin the lines written meanwhile further in."""
        self._move_in(amount)
        try:
            yield
        finally:
            self._move_in(-amount)

    def _move_in(self, amount: int) -> None:
        self._indent += amount
        if self._writer is not None:
            self._writer.indent(amount * self.indent_num_spaces)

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

    def print_dictionary(
        self,
        elems: Mapping[K, V],
        print_key: Callable[[K], object],
        print_value: Callable[[V], object],
        delimiter: str = ", ",
    ) -> None:
        """Write `key=value` for each entry, with a function for either."""

        def print_entry(entry: tuple[K, V]) -> None:
            print_key(entry[0])
            self.print_string("=")
            print_value(entry[1])

        self.print_list(elems.items(), print_entry, delimiter)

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

    # ---- Numbers --------------------------------------------------------------------------------

    def print_int(self, value: int, type: Attribute | None = None) -> None:
        """Write an integer. One of type `i1` is `true` or `false`."""
        self.print_string(("true" if value else "false") if type == i1 else f"{value:d}")

    def print_float(self, value: float, type: AnyFloat) -> None:
        """Write a number of a type with a dot."""
        FloatAttr(value, type).print_without_type(self)

    def print_complex_int(self, value: tuple[int, int], type: ComplexType[IntegerType]) -> None:
        """Write a complex number whose parts are integers."""
        with self.in_parens():
            self.print_list(value, lambda part: self.print_int(part, type.element_type), ",")

    def print_complex_float(self, value: tuple[float, float], type: ComplexType[AnyFloat]) -> None:
        """Write a complex number whose parts have a dot."""
        with self.in_parens():
            self.print_list(value, lambda part: self.print_float(part, type.element_type), ",")

    def print_complex(
        self,
        value: tuple[float, float] | tuple[int, int],
        type: ComplexType[IntegerType | AnyFloat],
    ) -> None:
        """Write a complex number."""
        if isinstance(type.element_type, IntegerType):
            self.print_complex_int(
                cast(tuple[int, int], value), cast(ComplexType[IntegerType], type)
            )
        else:
            self.print_complex_float(value, cast(ComplexType[AnyFloat], type))

    def print_dimension_list(self, dims: Sequence[int]) -> None:
        """Write the sizes of a shape, as in `4x?x2`."""
        self.print_string("x".join("?" if dim == DYNAMIC_INDEX else str(dim) for dim in dims))

    # ---- Types and attributes -------------------------------------------------------------------

    def print_attribute(self, attribute: Attribute) -> None:
        """Write a type or an attribute."""
        if self._writer is not None:
            self._writer.attribute(attribute)
        else:
            self.print_string(str(attribute))

    def print_attribute_without_type(self, attribute: TypedAttribute) -> None:
        """Write an attribute of the package where its type is known from elsewhere."""
        self.print_string(attribute._text_without_type())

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
        reserved = set(reserved_attr_names)
        left = {k: v for k, v in attributes.items() if k not in reserved}
        if left:
            self.print_string(" attributes " if print_keyword else " ")
            self.print_attr_dict(left)
        return bool(left)

    def print_function_type(
        self, input_types: Iterable[Attribute], output_types: Iterable[Attribute]
    ) -> None:
        """Write `(a, b) -> c`."""
        inputs, outputs = tuple(input_types), tuple(output_types)
        with self.in_parens():
            self.print_list(inputs, self.print_attribute)
        self.print_string(" -> ")
        if len(outputs) == 1 and not isinstance(outputs[0], FunctionType):
            self.print_attribute(outputs[0])
        else:
            with self.in_parens():
                self.print_list(outputs, self.print_attribute)

    # ---- Values, blocks and regions -------------------------------------------------------------

    def print_ssa_value(self, value: SSAValue) -> str:
        """Write the name of a value, and give it without the `%`."""
        if self._writer is not None:
            return self._writer.value(value)
        name = self.ssa_name_state.get_ssa_value_name_spelling(value)
        self.print_string(f"%{name}")
        return name

    def print_operand(self, operand: SSAValue) -> None:
        """Write the name of a value."""
        self.print_ssa_value(operand)

    def print_operands(self, operands: Iterable[SSAValue]) -> None:
        """Write `(%a, %b)`."""
        with self.in_parens():
            self.print_list(operands, self.print_operand)

    def print_block_name(self, block: Block) -> str:
        """Write the name of a block, and give it without the `^`."""
        if self._writer is not None:
            return self._writer.block_name(block)
        name = self.ssa_name_state.get_block_name_spelling(block)
        self.print_string(f"^{name}")
        return name

    def print_successors(self, successors: Sequence[Block]) -> None:
        """Write ` [^a, ^b]`, and nothing for no blocks."""
        if successors:
            self.print_string(" ")
            with self.in_square_brackets():
                self.print_list(successors, self.print_block_name)

    def print_block_argument(self, arg: BlockArgument, print_type: bool = True) -> None:
        """Write `%arg : type`, or only the name."""
        self.print_ssa_value(arg)
        if print_type:
            self.print_string(": ")
            self.print_attribute(arg.type)
            if self.print_debuginfo:
                self.print_string(" ")
                self.print_attribute(arg.location)

    def print_block(
        self, block: Block, print_block_args: bool = True, print_block_terminator: bool = True
    ) -> None:
        """Write a block on lines of its own.

        Its name with its arguments, and its last operation, can be left out.
        """
        if self._writer is not None:
            self._writer.block(block, print_block_args, print_block_terminator)
        else:
            name = self.ssa_name_state.get_name_spelling
            parts = (print_block_args, print_block_terminator)
            self.print_string(block._text(self._style, name, *parts))

    def print_region(
        self,
        region: Region,
        print_entry_block_args: bool = True,
        print_empty_block: bool = True,
        print_block_terminators: bool = True,
    ) -> None:
        """Write `{...}`.

        The arguments of the first block, the name of an empty first block, and the last operation
        of the first block can be left out.
        """
        parts = (print_entry_block_args, print_empty_block, print_block_terminators)
        if self._writer is not None:
            self._writer.region(region, *parts)
        else:
            name = self.ssa_name_state.get_name_spelling
            self.print_string(region._text(self._style, name, *parts))

    def print_regions(self, regions: Sequence[Region]) -> None:
        """Write ` ({...}, {...})`, and nothing for no regions."""
        if regions:
            self.print_string(" ")
            with self.in_parens():
                self.print_list(regions, self.print_region)

    # ---- Operations -----------------------------------------------------------------------------

    def print_op(self, op: Operation) -> None:
        """Write an operation with all in it.

        If the printer has given names before, they stay. Otherwise the names are those of MLIR.
        """
        if self._writer is not None:
            self._writer.op(op)
        elif self.ssa_name_state:
            self.print_string(op._text(self._style, self.ssa_name_state.get_name_spelling))
        else:
            self.print_string(op._text(self._style))

    def print_op_with_default_format(self, op: Operation) -> None:
        """Write what follows the name of an operation in the generic form."""
        if self._writer is not None:
            self._writer.generic(op)
            return
        self.print_operands(op.operands)
        self.print_successors(op.successors)
        if op.properties:
            self.print_string(" ")
            with self.in_angle_brackets():
                self.print_attr_dict(op.properties)
        self.print_regions(op.regions)
        self.print_op_attributes(op.attributes)
        self.print_string(" : ")
        self.print_operation_type(op)

    def print_operation_type(self, op: Operation) -> None:
        """Write the types of the operands and results, as `(a, b) -> c`."""
        self.print_function_type(op.operand_types, op.result_types)
        if self.print_debuginfo:
            self.print_string(" ")
            self.print_attribute(op.location)

    def enter_scope(self) -> None:
        """Begin an isolated operation. Its values can have names that others have elsewhere."""
        self.ssa_name_state.enter_scope()

    def exit_scope(self) -> None:
        """End it."""
        self.ssa_name_state.exit_scope()
