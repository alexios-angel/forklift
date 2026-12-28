# Adapted from xDSL (849fa62), xdsl/utils/exceptions.py. See NOTICE.

"""The exceptions of the package, except for `forklift.ir.ErasedError`."""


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


class ParseError(Exception):
    """A text can't be read. The message says where, and shows the line."""

    def __init__(self, message: str, msg: str = "", place: int | None = None) -> None:
        """Take the whole message, what is wrong without the place, and the place in bytes."""
        super().__init__(message)
        self.msg = msg or message
        self.place = place


class PyRDLError(Exception):
    """A declaration written in Python isn't right."""


class PyRDLOpDefinitionError(PyRDLError):
    """The declaration of an operation isn't right."""


class PyRDLAttrDefinitionError(PyRDLError):
    """The declaration of an attribute isn't right."""


class PyRDLTypeError(TypeError, PyRDLError):
    """A declaration uses a type that it can't use."""
