"""Reading text.

Rust reads whatever MLIR has a syntax for. `Parser` is xDSL's way to ask for that, and to read the
parameters of an attribute that is declared in Python.

The helpers for marks, words, numbers and lists are adapted from xDSL (849fa62),
`xdsl/parser/generic_parser.py`, `base_parser.py` and `core.py`. See NOTICE.
"""

from __future__ import annotations

from collections.abc import Callable, Collection, Generator, Iterable, Sequence
from contextlib import AbstractContextManager, contextmanager
from dataclasses import dataclass
from enum import Enum
from typing import NamedTuple, NoReturn, TypeVar

from forklift import _native
from forklift.context import Context
from forklift.dialects.builtin import (
    DictionaryAttr,
    FunctionType,
    LocationAttr,
    ModuleOp,
    StringAttr,
)
from forklift.ir import (
    Attribute,
    Block,
    Data,
    Operation,
    ParametrizedAttribute,
    Region,
    SSAValue,
    TypeAttribute,
)
from forklift.utils.str_enum import StrEnum

__all__ = ["AttrParser", "Parser", "Span", "UnresolvedOperand"]

T = TypeVar("T")
EnumT = TypeVar("EnumT", bound=StrEnum)


class Span(NamedTuple):
    """A piece of the text. The places count bytes."""

    start: int
    end: int
    text: str


@dataclass(frozen=True)
class UnresolvedOperand:
    """The name of a value in the text, before it is known what it stands for."""

    span: Span
    index: int = 0

    @property
    def operand_name(self) -> str:
        """The name, without the `%`."""
        return self.span.text[1:]


def read_parameters(
    cls: type[Data | ParametrizedAttribute], names: _native.Names, text: str
) -> Attribute:
    """Make an attribute of a class that is declared in Python from what follows its name."""
    parser = Parser.__new__(Parser)
    parser.start(names, text, "<attribute>")
    if issubclass(cls, ParametrizedAttribute):
        attr = cls.new(cls.parse_parameters(parser))
    else:
        attr = cls.new(cls.parse_parameter(parser))
    if parser.token()[0] != "end":
        parser.raise_error(f"unexpected text after the parameters of {cls.name}")
    return attr


class Parser(_native.Reader):
    """Reads a text piece by piece, or all at once with `parse_module`."""

    ctx: Context

    class Delimiter(Enum):
        """What is around a list."""

        PAREN = ("(", ")")
        ANGLE = ("<", ">")
        SQUARE = ("[", "]")
        BRACES = ("{", "}")
        METADATA_TOKEN = ("{-#", "#-}")
        NONE = None

    @dataclass(frozen=True)
    class Argument:
        """An argument of a region that is named before the region."""

        name: Span
        type: Attribute
        location: LocationAttr | None = None

    @dataclass(frozen=True)
    class UnresolvedArgument:
        """The name of such an argument, before its type is known."""

        name: Span

        def resolve(self, type: Attribute) -> Parser.Argument:
            """Give it a type."""
            return Parser.Argument(self.name, type)

    def __init__(self, ctx: Context, input: str | bytes, name: str = "<unknown>") -> None:
        """Begin to read a text. The name of its file is used in errors and locations."""
        text = input.decode() if isinstance(input, bytes) else input
        self.ctx = ctx
        self.start(ctx.names_for(text), text, name)

    # ---- Places and errors ----------------------------------------------------------------------

    @property
    def pos(self) -> int:
        """Where the next token begins."""
        return self.token()[2]

    def _span(self) -> Span:
        _, text, start, end = self.token()
        return Span(start, end, text)

    def raise_error(
        self,
        msg: str,
        at_position: Span | int | None = None,
        end_position: int | None = None,  # noqa: ARG002 - errors show where something begins
    ) -> NoReturn:
        """Raise a `ParseError` about a place, or about the next token."""
        place = at_position.start if isinstance(at_position, Span) else at_position
        raise self.error(msg, place)

    def expect(self, try_parse: Callable[[], T | None], error_message: str) -> T:
        """Read something that has to be there."""
        found = try_parse()
        if found is None:
            self.raise_error(error_message)
        return found

    # ---- Marks and words ------------------------------------------------------------------------

    def parse_optional_characters(self, text: str) -> str | None:
        """Go past a mark or word, if it is next."""
        return text if self.accept(text) else None

    def parse_characters(self, text: str, context_msg: str = "") -> str:
        """Go past a mark or word."""
        if not self.accept(text):
            self.raise_error(f"'{text}' expected{context_msg}")
        return text

    def parse_optional_punctuation(self, punctuation: str) -> str | None:
        """Go past a mark, if it is next."""
        return self.accept_kind(punctuation)

    def parse_punctuation(self, punctuation: str, context_msg: str = "") -> str:
        """Go past a mark."""
        if self.accept_kind(punctuation) is None:
            self.raise_error(f"Expected '{punctuation}'{context_msg}")
        return punctuation

    def parse_optional_keyword(self, keyword: str) -> str | None:
        """Go past a word, if it is next."""
        is_next = self.token()[:2] == ("word", keyword)
        return self.accept_kind("word") if is_next else None

    def parse_keyword(self, keyword: str, context_msg: str = "") -> str:
        """Go past a word."""
        if self.parse_optional_keyword(keyword) is None:
            self.raise_error(f"Expected '{keyword}'{context_msg}")
        return keyword

    def parse_optional_keyword_in(self, keywords: Collection[str]) -> str | None:
        """Read one of some words, if one is next."""
        kind, text = self.token()[:2]
        return self.accept_kind("word") if kind == "word" and text in keywords else None

    def parse_keyword_in(self, keywords: Collection[str], context_msg: str = "") -> str:
        """Read one of some words."""
        expected = ", ".join(f"'{k}'" for k in sorted(keywords))
        found = self.parse_optional_keyword_in(keywords)
        if found is None:
            self.raise_error(f"Expected one of {expected}{context_msg}")
        return found

    def parse_optional_identifier(self) -> str | None:
        """Read a word, if one is next."""
        return self.accept_kind("word")

    def parse_identifier(self, *, context_msg: str = "") -> str:
        """Read a word."""
        return self.expect(self.parse_optional_identifier, f"identifier expected{context_msg}")

    def parse_optional_str_enum(self, enum_type: type[EnumT]) -> EnumT | None:
        """Read one of the values of an enum, if a word or a text in quotes is next."""
        place = self._span()
        value = self.parse_optional_identifier_or_str_literal()
        if value is not None and value not in enum_type.__members__.values():
            self._raise_wrong_value(enum_type, place)
        return None if value is None else enum_type(value)

    def parse_str_enum(self, enum_type: type[EnumT]) -> EnumT:
        """Read one of the values of an enum."""
        found = self.parse_optional_str_enum(enum_type)
        if found is None:
            self._raise_wrong_value(enum_type, self._span())
        return found

    def _raise_wrong_value(self, enum_type: type[EnumT], place: Span) -> NoReturn:
        *others, last = (f"`{value}`" for value in enum_type)
        expected = f"{', '.join(others)}, or {last}" if others else last
        self.raise_error(f"Expected {expected}.", place)

    # ---- Numbers and texts in quotes ------------------------------------------------------------

    def parse_optional_boolean(self) -> bool | None:
        """Read `true` or `false`, if it is next."""
        word = self.parse_optional_keyword_in(("true", "false"))
        return None if word is None else word == "true"

    def parse_boolean(self, context_msg: str = "") -> bool:
        """Read `true` or `false`."""
        return self.expect(self.parse_optional_boolean, f"Expected boolean literal{context_msg}")

    def _optional_literal(self, negative: bool, kinds: Collection[str]) -> int | float | None:
        """Read a number of one of the kinds, with a `-` before it if that is allowed."""
        minus = negative and self.accept("-")
        if "integer" in kinds and (text := self.accept_kind("integer")) is not None:
            value = int(text, 16 if text.startswith("0x") else 10)
        elif "float" in kinds and (text := self.accept_kind("float")) is not None:
            value = float(text)
        elif minus:
            self.raise_error(f"Expected {' or '.join(kinds)} literal after '-'")
        else:
            return None
        return -value if minus else value

    def parse_optional_integer(
        self, allow_boolean: bool = True, allow_negative: bool = True
    ) -> int | None:
        """Read an integer, if one is next."""
        if allow_boolean and (truth := self.parse_optional_boolean()) is not None:
            return int(truth)
        value = self._optional_literal(allow_negative, ("integer",))
        return None if value is None else int(value)

    def parse_integer(
        self, allow_boolean: bool = True, allow_negative: bool = True, context_msg: str = ""
    ) -> int:
        """Read an integer."""
        return self.expect(
            lambda: self.parse_optional_integer(allow_boolean, allow_negative),
            f"Expected integer literal{context_msg}",
        )

    def parse_optional_float(self, *, allow_negative: bool = True) -> float | None:
        """Read a number with a dot, if one is next."""
        return self._optional_literal(allow_negative, ("float",))

    def parse_float(self, *, allow_negative: bool = True) -> float:
        """Read a number with a dot."""
        return self.expect(
            lambda: self.parse_optional_float(allow_negative=allow_negative),
            "Expected float literal",
        )

    def parse_optional_number(self, *, allow_boolean: bool = False) -> int | float | None:
        """Read an integer or a number with a dot, if one is next."""
        value = self._optional_literal(True, ("integer", "float"))
        if value is None and allow_boolean:
            truth = self.parse_optional_boolean()
            return None if truth is None else int(truth)
        return value

    def parse_number(self, allow_boolean: bool = False, context_msg: str = "") -> int | float:
        """Read an integer or a number with a dot."""
        kinds = "integer, boolean, or float" if allow_boolean else "integer or float"
        return self.expect(
            lambda: self.parse_optional_number(allow_boolean=allow_boolean),
            f"{kinds} literal expected{context_msg}",
        )

    def parse_optional_bytes_literal(self) -> bytes | None:
        """Read the bytes of a text in quotes, if one is next."""
        return self.accept_text() if self.token()[0] == "string" else None

    def parse_bytes_literal(self, context_msg: str = "") -> bytes:
        """Read the bytes of a text in quotes."""
        return self.expect(
            self.parse_optional_bytes_literal, f"bytes literal expected{context_msg}"
        )

    def parse_optional_str_literal(self) -> str | None:
        """Read a text in quotes, if one is next."""
        found = self.parse_optional_bytes_literal()
        return None if found is None else found.decode()

    def parse_str_literal(self, context_msg: str = "") -> str:
        """Read a text in quotes."""
        return self.expect(self.parse_optional_str_literal, f"string literal expected{context_msg}")

    def parse_optional_identifier_or_str_literal(self) -> str | None:
        """Read a word or a text in quotes, if one is next."""
        word = self.parse_optional_identifier()
        return self.parse_optional_str_literal() if word is None else word

    def parse_identifier_or_str_literal(self, context_msg: str = "") -> str:
        """Read a word or a text in quotes."""
        return self.expect(
            self.parse_optional_identifier_or_str_literal,
            f"identifier or string literal expected{context_msg}",
        )

    # ---- Lists ----------------------------------------------------------------------------------

    def parse_list(
        self,
        delimiter: Delimiter,
        parse: Callable[[], T],
        separator: str = ",",
        context_msg: str = "",
    ) -> list[T]:
        """Read some things with a mark between them. Only one with delimiters can be empty."""
        start, end = delimiter.value or ("", "")
        if start:
            self.parse_characters(start, context_msg)
            if self.accept(end):
                return []
        found = [parse()]
        while self.accept(separator):
            found.append(parse())
        if end:
            self.parse_characters(end, context_msg)
        return found

    def parse_comma_separated_list(
        self, delimiter: Delimiter, parse: Callable[[], T], context_msg: str = ""
    ) -> list[T]:
        """Read some things with commas between them."""
        return self.parse_list(delimiter, parse, ",", context_msg)

    def parse_optional_comma_separated_list(
        self, delimiter: Delimiter, parse: Callable[[], T], context_msg: str = ""
    ) -> list[T] | None:
        """Read some things with commas between them, if the delimiter is next."""
        if delimiter is self.Delimiter.NONE:
            raise ValueError(
                "Cannot use `Delimiter.NONE` with `parse_optional_comma_separated_list`. Use "
                "`parse_optional_undelimited_comma_separated_list` instead."
            )
        if self.token()[1] != delimiter.value[0]:
            return None
        return self.parse_list(delimiter, parse, ",", context_msg)

    def parse_optional_undelimited_comma_separated_list(
        self, parse_optional: Callable[[], T | None], parse: Callable[[], T]
    ) -> list[T] | None:
        """Read some things with commas between them, if the first one is there."""
        first = parse_optional()
        if first is None:
            return None
        return [first, *(self.parse_list(self.Delimiter.NONE, parse) if self.accept(",") else ())]

    @contextmanager
    def delimited(self, start: str, end: str) -> Generator[None]:
        """Go past a mark before and one after what is read meanwhile."""
        self.parse_characters(start)
        yield
        self.parse_characters(end)

    def in_angle_brackets(self) -> AbstractContextManager[None]:
        """Go past `<` before and `>` after what is read meanwhile."""
        return self.delimited("<", ">")

    def in_square_brackets(self) -> AbstractContextManager[None]:
        """Go past `[` before and `]` after what is read meanwhile."""
        return self.delimited("[", "]")

    def in_parens(self) -> AbstractContextManager[None]:
        """Go past `(` before and `)` after what is read meanwhile."""
        return self.delimited("(", ")")

    def in_braces(self) -> AbstractContextManager[None]:
        """Go past `{` before and `}` after what is read meanwhile."""
        return self.delimited("{", "}")

    # ---- Types and attributes -------------------------------------------------------------------

    def parse_optional_type(self) -> TypeAttribute | None:
        """Read a type, if one is next."""
        return self.parse_type() if self.sees_type() else None

    def parse_type(self) -> TypeAttribute:
        """Read a type."""
        return self.read_type()

    def parse_optional_attribute(self) -> Attribute | None:
        """Read a type or an attribute, if one is next."""
        return self.parse_attribute() if self.sees_type() or self.sees_attribute() else None

    def parse_attribute(self) -> Attribute:
        """Read a type or an attribute."""
        return self.read_attribute()

    def parse_paramattr_parameters(self, skip_white_space: bool = True) -> list[Attribute]:  # noqa: ARG002
        """Read `<a, b>`, or nothing for no parameters."""
        found = self.parse_optional_comma_separated_list(
            self.Delimiter.ANGLE, self.parse_attribute, " for attribute parameters"
        )
        return found or []

    def parse_function_type(self) -> FunctionType:
        """Read `(a, b) -> c`."""
        place = self.pos
        found = self.read_type()
        if not isinstance(found, FunctionType):
            self.raise_error("function type expected", place)
        return found

    def parse_optional_attr_dict(self) -> dict[str, Attribute]:
        """Read `{name = attribute}`, or nothing for no attributes."""
        return self.read_dict() if self.token()[1] == "{" else {}

    def parse_optional_attr_dict_with_keyword(
        self, reserved_attr_names: Iterable[str] = ()
    ) -> DictionaryAttr | None:
        """Read `attributes {name = attribute}`, if it is next. Some names can't be used."""
        if self.parse_optional_keyword("attributes") is None:
            return None
        return self._attr_dict_without(reserved_attr_names)

    def parse_optional_attr_dict_with_reserved_attr_names(
        self, reserved_attr_names: Iterable[str] = ()
    ) -> DictionaryAttr | None:
        """Read `{name = attribute}`, if it is next. Some names can't be used."""
        return self._attr_dict_without(reserved_attr_names) if self.token()[1] == "{" else None

    def _attr_dict_without(self, reserved: Iterable[str]) -> DictionaryAttr:
        place = self.pos
        found = self.read_dict()
        if used := found.keys() & set(reserved):
            names = ", ".join(sorted(used))
            self.raise_error(f"The attributes {names} are reserved and can't be given here", place)
        return DictionaryAttr(found)

    def parse_optional_properties_dict(self) -> dict[str, Attribute]:
        """Read `<{name = attribute}>`, or nothing for no properties."""
        if not self.accept("<"):
            return {}
        found = self.read_dict()
        self.parse_punctuation(">")
        return found

    def parse_optional_location(self) -> LocationAttr | None:
        """Read `loc(...)`, if it is next."""
        return self.read_location()

    def parse_optional_symbol_name(self) -> StringAttr | None:
        """Read `@name`, if it is next."""
        if self.token()[0] != "@" or (name := self.accept_text()) is None:
            return None
        return StringAttr(name.decode())

    def parse_symbol_name(self) -> StringAttr:
        """Read `@name`."""
        return self.expect(self.parse_optional_symbol_name, "expect symbol name")

    def parse_optional_visibility_keyword(self) -> StringAttr | None:
        """Read `public`, `nested` or `private`, if it is next."""
        word = self.parse_optional_keyword_in(("public", "nested", "private"))
        return None if word is None else StringAttr(word)

    def parse_visibility_keyword(self) -> StringAttr:
        """Read `public`, `nested` or `private`."""
        return self.expect(
            self.parse_optional_visibility_keyword, "expect symbol visibility keyword"
        )

    # ---- Values and blocks ----------------------------------------------------------------------

    def parse_optional_unresolved_operand(self) -> UnresolvedOperand | None:
        """Read `%name` or `%name#1`, if it is next."""
        place = self._span()
        if self.accept_kind("%") is None:
            return None
        index = self._span()
        if self.accept_kind("#") is None:
            return UnresolvedOperand(place)
        if not index.text[1:].isdecimal():
            self.raise_error("Expected integer as SSA value tuple index", index)
        return UnresolvedOperand(place, int(index.text[1:]))

    def parse_unresolved_operand(self, msg: str = "operand expected") -> UnresolvedOperand:
        """Read `%name` or `%name#1`."""
        return self.expect(self.parse_optional_unresolved_operand, msg)

    def resolve_operand(self, operand: UnresolvedOperand, type: Attribute) -> SSAValue:
        """Find the value for a name. If nothing has the name yet, another one stands in for it."""
        return self.value_at(operand.span.start, type)

    def resolve_operands(
        self,
        args: Sequence[UnresolvedOperand],
        input_types: Sequence[Attribute],
        error_pos: int,
    ) -> Sequence[SSAValue]:
        """Find the values for some names, with a type for each."""
        if len(args) != len(input_types):
            self.raise_error(
                f"expected {len(input_types)} operand types but had {len(args)}", error_pos
            )
        return [self.resolve_operand(*one) for one in zip(args, input_types, strict=True)]

    def parse_optional_operand(self, type: Attribute) -> SSAValue | None:
        """Read the name of a value of some type, if one is next."""
        operand = self.parse_optional_unresolved_operand()
        return None if operand is None else self.resolve_operand(operand, type)

    def parse_operand(self, type: Attribute, *, msg: str = "Expected an operand.") -> SSAValue:
        """Read the name of a value of some type."""
        return self.resolve_operand(self.parse_unresolved_operand(msg), type)

    def _register_ssa_definition(
        self,
        name_spelling: str,  # noqa: ARG002 - the place says it too
        values: Sequence[SSAValue],
        span: Span,
    ) -> None:
        """Let a name in the text stand for some values."""
        for number, value in enumerate(values):
            self.define(span.start, number, value)

    def parse_optional_argument(
        self, expect_type: bool = True
    ) -> UnresolvedArgument | Argument | None:
        """Read `%name : type`, or only the name, if it is next."""
        name = self._span()
        if self.accept_kind("%") is None:
            return None
        if not expect_type:
            return self.UnresolvedArgument(name)
        self.parse_punctuation(":", " after block argument name!")
        return self.Argument(name, self.parse_type())

    def parse_argument(self, *, expect_type: bool = True) -> UnresolvedArgument | Argument:
        """Read `%name : type`, or only the name."""
        return self.expect(
            lambda: self.parse_optional_argument(expect_type), "Expected block argument!"
        )

    def parse_optional_successor(self) -> Block | None:
        """Read the name of a block, if one is next."""
        return self.read_successor() if self.token()[0] == "^" else None

    def parse_successor(self) -> Block:
        """Read the name of a block."""
        return self.expect(self.parse_optional_successor, "successor expected")

    # ---- Regions and operations -----------------------------------------------------------------

    def parse_optional_region(self, arguments: Sequence[Argument] | None = None) -> Region | None:
        """Read `{...}`, if it is next. The arguments of its first block can be given."""
        if self.token()[1] != "{":
            return None
        return self.read_region([(a.name.start, a.type, a.location) for a in arguments or ()])

    def parse_region(self, arguments: Sequence[Argument] | None = None) -> Region:
        """Read `{...}`. The arguments of its first block can be given."""
        return self.expect(lambda: self.parse_optional_region(arguments), "Expected region!")

    def parse_region_list(self) -> list[Region]:
        """Read `({...}, {...})`, or nothing for no regions."""
        found = self.parse_optional_comma_separated_list(self.Delimiter.PAREN, self.parse_region)
        return found or []

    def parse_optional_operation(self) -> Operation | None:
        """Read an operation, if one is next. It is in no block then."""
        return self.read_operation() if self.token()[0] in ("%", "word", "string") else None

    def parse_operation(self) -> Operation:
        """Read an operation. It is in no block then."""
        return self.expect(self.parse_optional_operation, "operation expected")

    def parse_op(self) -> Operation:
        """Read an operation. It is in no block then."""
        return self.parse_operation()

    def parse_module(self, allow_implicit_module: bool = True) -> ModuleOp:
        """Read all that is left.

        A text without a module around what it has is read as one, if that is allowed.
        """
        place = self.pos
        found = self.read_rest() if allow_implicit_module else self.parse_operation()
        if not isinstance(found, ModuleOp):
            self.raise_error("builtin.module operation expected", place)
        return found


AttrParser = Parser
"""xDSL has a class of its own for reading attributes."""
