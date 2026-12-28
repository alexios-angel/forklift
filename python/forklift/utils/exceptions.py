# Adapted from xDSL (849fa62), xdsl/utils/exceptions.py. See NOTICE.

"""The exceptions of the package, except for `forklift.ir.ErasedError`."""

from __future__ import annotations

from collections.abc import Sequence
from typing import TYPE_CHECKING

if TYPE_CHECKING:
    from forklift.ir import Attribute
    from forklift.utils.lexer import Span


class UnregisteredConstructException(Exception):
    """A dialect, operation, type or attribute isn't registered."""


class AlreadyRegisteredConstructException(Exception):
    """A dialect, operation, type or attribute is registered twice."""


class DiagnosticException(Exception):
    """Something is wrong with a program. What is said about it is meant for its author."""


class VerifyException(DiagnosticException):
    """A program breaks a rule."""


class PassFailedException(DiagnosticException):
    """A pass can't do its work on a program."""


class InvalidIRException(Exception):
    """A program isn't put together as it has to be."""


class BuilderNotFoundException(Exception):
    """An attribute can't be made from what was given."""

    def __init__(self, attribute: type[Attribute], args: tuple[object, ...]) -> None:
        """Take the class of the attribute, and what was given."""
        super().__init__(f"No builder found for attribute {attribute} with arguments {args}")
        self.attribute = attribute


class ParseError(Exception):
    """A text can't be read. The message says where, and shows the line."""

    def __init__(self, span: Span[str] | Span[bytes], msg: str, message: str | None = None) -> None:
        """Take the part of the text that is wrong, and what is wrong with it.

        `message` is what the exception shows, if that is known already.
        """
        super().__init__(span.print_with_context(msg) if message is None else message)
        self.span = span
        self.msg = msg


class MultipleSpansParseError(ParseError):
    """A text can't be read, and other parts of it have to do with that."""

    def __init__(
        self,
        span: Span[str] | Span[bytes],
        msg: str,
        ref_text: str | None,
        refs: Sequence[tuple[Span[str] | Span[bytes], str | None]],
        message: str | None = None,
    ) -> None:
        """Take what `ParseError` takes, and the other parts with something about each."""
        if message is None:
            message = span.print_with_context(msg)
            if ref_text is not None:
                message += f"{ref_text}\n"
            message += "".join(f"{other.print_with_context(about)}\n" for other, about in refs)
        super().__init__(span, msg, message)
        self.ref_text = ref_text
        self.refs = refs


class PyRDLError(Exception):
    """A declaration written in Python isn't right."""


class PyRDLOpDefinitionError(PyRDLError):
    """The declaration of an operation isn't right."""


class PyRDLAttrDefinitionError(PyRDLError):
    """The declaration of an attribute isn't right."""


class PyRDLTypeError(TypeError, PyRDLError):
    """A declaration uses a type that it can't use."""
