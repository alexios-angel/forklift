"""Operations, blocks, regions, values, types and attributes.

The classes, their methods and their messages are those of `xdsl.ir`, so code moves over by changing
its imports. The work is done in Rust: an `Operation`, `Block`, `Region` or `SSAValue` is a handle
that says where something is in a module. Using one after the thing was erased raises `ErasedError`.

The classes for attributes and dialects are ported from xDSL (849fa62), `xdsl/ir/core.py`. See
NOTICE.
"""

from __future__ import annotations

from abc import ABC, abstractmethod
from collections.abc import Callable, Hashable, Iterable, Iterator, Mapping, Reversible, Sequence
from dataclasses import dataclass, field
from itertools import chain
from typing import TYPE_CHECKING, Any, ClassVar, Generic, NoReturn, Self, TypeAlias, cast, overload

from typing_extensions import TypeVar

from forklift import _native
from forklift._native import (
    BlockArgument,
    ErasedError,
    ErasedSSAValue,
    IRUses,
    OpOperands,
    OpResult,
    SSAValue,
    Use,
)
from forklift.traits import OpTrait, OpTraitInvT
from forklift.utils.exceptions import VerifyException

if TYPE_CHECKING:
    from forklift.dialects.builtin import LocationAttr
    from forklift.irdl import ParamAttrDef
    from forklift.parser import AttrParser, Parser
    from forklift.printer import Printer

__all__ = [
    "Attribute",
    "AttributeCovT",
    "AttributeInvT",
    "Block",
    "BlockArgument",
    "BlockOps",
    "BuiltinAttribute",
    "Data",
    "DataElement",
    "Dialect",
    "ErasedError",
    "ErasedSSAValue",
    "IRNode",
    "IRUses",
    "OpOperands",
    "OpResult",
    "OpSuccessors",
    "OpT",
    "OpTrait",
    "OpTraitInvT",
    "OpTraits",
    "OpaqueSyntaxAttribute",
    "OperandArg",
    "Operation",
    "OperationInvT",
    "ParametrizedAttribute",
    "Region",
    "RegionBlocks",
    "SSAValue",
    "SSAValues",
    "SpacedOpaqueSyntaxAttribute",
    "TypeAttribute",
    "TypedAttribute",
    "Use",
]

OpT = TypeVar("OpT", bound="Operation")
OperationInvT = TypeVar("OperationInvT", bound="Operation")
InterfaceT = TypeVar("InterfaceT")

# ---- Dialects -----------------------------------------------------------------------------------


@dataclass
class Dialect:
    """A set of operations and attributes with a common first name."""

    _name: str
    _operations: list[type[Operation]] = field(default_factory=list)
    _attributes: list[type[Attribute]] = field(default_factory=list)
    _interfaces: list[Any] = field(default_factory=list)

    @property
    def operations(self) -> Iterator[type[Operation]]:
        """The classes of its operations."""
        return iter(self._operations)

    @property
    def attributes(self) -> Iterator[type[Attribute]]:
        """The classes of its attributes and types."""
        return iter(self._attributes)

    @property
    def name(self) -> str:
        """The first name, without the dot."""
        return self._name

    @staticmethod
    def split_name(name: str) -> tuple[str, str]:
        """Split the name of an operation or attribute into the dialect's and its own."""
        first, dot, second = name.partition(".")
        if not dot:
            raise ValueError(f"Invalid operation or attribute name {name}.")
        return first, second

    def get_interface(self, interface: type[InterfaceT]) -> InterfaceT | None:
        """Give what the dialect has for an interface, if anything."""
        return next((i for i in self._interfaces if isinstance(i, interface)), None)

    def has_interface(self, interface: type) -> bool:
        """Tell whether the dialect has something for an interface."""
        return self.get_interface(interface) is not None


# ---- Attributes ---------------------------------------------------------------------------------


@dataclass(frozen=True, eq=False)
class Attribute(_native.Attribute, ABC):
    """Something known when a program is compiled: a type, or data that an operation keeps.

    Rust keeps each attribute once. Two are equal if Rust has them as one.
    """

    name: ClassVar[str] = field(init=False, repr=False)

    def __post_init__(self) -> None:
        """Check the attribute as soon as it is made."""
        try:
            self._verify()
        except VerifyException as e:
            raise ValueError(str(e)) from e

    def _verify(self) -> None:
        self.verify()
        raise TypeError("Attributes should only be Data or ParametrizedAttribute")

    def verify(self) -> None:
        """Raise a `VerifyException` if the attribute isn't right."""

    @classmethod
    def _declaration(cls) -> int | None:
        """Give Rust's number for the class. MLIR's own attributes have none."""
        number = cls.__dict__.get("_declaration_number")
        if number is None:
            dialect, name = Dialect.split_name(cls.name)
            is_type = issubclass(cls, TypeAttribute)
            if cls.__module__.startswith("forklift.dialects."):
                number = _native.rust_attribute(cls, dialect, name, is_type)
            if number is None:
                number = _native.declare_attribute(cls, dialect, name, is_type)
            type.__setattr__(cls, "_declaration_number", number)
        return number


@dataclass(frozen=True, init=False, eq=False)
class BuiltinAttribute(Attribute, ABC):
    """An attribute of MLIR's own dialect, whose text Rust reads and writes."""

    @classmethod
    def _declaration(cls) -> int | None:
        return None

    def print_builtin(self, printer: Printer) -> None:
        """Print the attribute."""
        printer.print_attribute(self)


class TypeAttribute(Attribute):
    """An attribute that is a type."""


class OpaqueSyntaxAttribute(Attribute):
    """An attribute written as `#dialect<name ...>` instead of `#dialect.name<...>`."""


class SpacedOpaqueSyntaxAttribute(OpaqueSyntaxAttribute):
    """An `OpaqueSyntaxAttribute` with a space after its name."""


DataElement = TypeVar("DataElement", covariant=True, bound=Hashable)
AttributeCovT = TypeVar("AttributeCovT", bound=Attribute, covariant=True, default=Attribute)
AttributeInvT = TypeVar("AttributeInvT", bound=Attribute, default=Attribute)


@dataclass(frozen=True)
class Data(Attribute, ABC, Generic[DataElement]):
    """An attribute that holds a Python object. Two are equal if the objects are."""

    data: DataElement

    def _verify(self) -> None:
        self.verify()

    @classmethod
    def new(cls, params: Any) -> Self:  # noqa: ANN401 - whatever the subclass holds
        """Make one from the object it holds, whatever the constructor of the class takes."""
        attr = cls.__new__(cls)
        Data.__init__(attr, params)
        return attr

    @classmethod
    def get(cls, attr: DataElement | Self) -> Self:  # ty: ignore[invalid-generic-class]
        """Make one from the object, unless it is one already."""
        return attr if isinstance(attr, cls) else cls.new(attr)

    @classmethod
    @abstractmethod
    def parse_parameter(cls, parser: AttrParser) -> DataElement:
        """Parse the attribute parameter."""

    @abstractmethod
    def print_parameter(self, printer: Printer) -> None:
        """Print the attribute parameter."""


@dataclass(frozen=True, init=False, eq=False)
class ParametrizedAttribute(Attribute):
    """An attribute made of other attributes."""

    def __init__(self, *parameters: Any) -> None:  # noqa: ANN401 - each converter takes its own
        """Make one from its parameters, in their order."""
        definition = self.get_irdl_definition()
        for (name, param), value in zip(definition.parameters, parameters, strict=True):
            converted = value if param.converter is None else param.converter(value)
            object.__setattr__(self, name, converted)
        super().__init__()

    @property
    def parameters(self) -> tuple[Attribute, ...]:
        """The parameters in their order."""
        return tuple(getattr(self, name) for name, _ in self.get_irdl_definition().parameters)

    @classmethod
    def new(cls, params: Sequence[Attribute]) -> Self:
        """Make one from its parameters, whatever the constructor of the class takes."""
        attr = cls.__new__(cls)
        for (name, _), value in zip(cls.get_irdl_definition().parameters, params, strict=True):
            object.__setattr__(attr, name, value)
        attr.__post_init__()
        return attr

    @classmethod
    def parse_parameters(cls, parser: AttrParser) -> Sequence[Attribute]:
        """Parse the attribute parameters."""
        return parser.parse_paramattr_parameters()

    def print_parameters(self, printer: Printer) -> None:
        """Print the attribute parameters."""
        printer.print_paramattr_parameters(self.parameters)

    @classmethod
    def get_irdl_definition(cls) -> ParamAttrDef:
        """Give the definition that `irdl_attr_definition` read from the class."""
        raise NotImplementedError(f"{cls.__name__} was not declared with irdl_attr_definition")

    def _verify(self) -> None:
        self.get_irdl_definition().verify(self)
        self.verify()


class TypedAttribute(ParametrizedAttribute, ABC):
    """An attribute whose value has a type, which is its parameter `type`."""

    @classmethod
    def get_type_index(cls) -> int:
        """Give the place of the type among the parameters. `irdl_attr_definition` sets this."""
        raise NotImplementedError(f"{cls.__name__} was not declared with irdl_attr_definition")

    def get_type(self) -> Attribute:
        """Give the type of the value."""
        return self.parameters[self.get_type_index()]

    @staticmethod
    def parse_with_type(parser: AttrParser, type: Attribute) -> TypedAttribute:
        """Parse the attribute when its type is known from elsewhere."""
        raise NotImplementedError

    def print_without_type(self, printer: Printer) -> None:
        """Print the attribute where its type is known from elsewhere."""
        raise NotImplementedError


# ---- Values -------------------------------------------------------------------------------------

SSAValueCovT = TypeVar("SSAValueCovT", bound=SSAValue[Any], default=SSAValue[Attribute])


class SSAValues(tuple[SSAValueCovT, ...], Generic[SSAValueCovT]):
    """Some values, and their types."""

    __slots__ = ()

    @property
    def types(self) -> tuple[Attribute, ...]:
        """The types of the values."""
        return tuple(value.type for value in self)

    @overload
    def __getitem__(self, idx: int) -> SSAValueCovT: ...
    @overload
    def __getitem__(self, idx: slice) -> SSAValues[SSAValueCovT]: ...
    def __getitem__(self, idx: Any) -> Any:  # ty: ignore[incompatible-method-override]
        """Give one value, or some as `SSAValues`."""
        found = tuple.__getitem__(self, idx)
        return SSAValues(found) if type(idx) is slice else found


# Rust's views don't inherit from anything, but they have all that a sequence has.
Sequence.register(OpOperands)
Mapping.register(_native.AttributeMap)

# ---- What operations, blocks and regions have in common -----------------------------------------


class _IRNode(ABC):
    @property
    @abstractmethod
    def parent_node(self) -> IRNode | None:
        """The operation, block or region directly around this one."""

    def is_ancestor(self, op: IRNode) -> bool:
        """Tell whether something is this, or is somewhere inside it."""
        around: IRNode | None = op
        while around is not None and around is not self:
            around = around.parent_node
        return around is self

    def get_toplevel_object(self) -> IRNode:
        """Give what is around all else that is around this."""
        current = cast("IRNode", self)
        while (parent := current.parent_node) is not None:
            current = parent
        return current


class OpTraits(Iterable[OpTrait]):
    """The traits of a kind of operation. They are made when they are first asked for."""

    gen_traits: Callable[[], tuple[OpTrait, ...]]
    _traits: frozenset[OpTrait] | None

    def __init__(self, gen_traits: Callable[[], tuple[OpTrait, ...]]) -> None:
        """Take the function that makes them. Traits can name operations that are declared later."""
        self.gen_traits = gen_traits
        self._traits = None

    @property
    def traits(self) -> frozenset[OpTrait]:
        """The traits."""
        if self._traits is None:
            self._traits = frozenset(self.gen_traits())
        return self._traits

    def add_trait(self, trait: OpTrait) -> None:
        """Add a trait to those of an operation that was declared already."""
        self._traits = self.traits | {trait}

    def __iter__(self) -> Iterator[OpTrait]:
        """Go through the traits, in no order."""
        return iter(self.traits)

    def __eq__(self, value: object, /) -> bool:
        """Tell whether both hold the same traits."""
        return isinstance(value, OpTraits) and self.traits == value.traits

    __hash__ = None


class OpSuccessors(Sequence["Block"]):
    """The blocks that an operation can jump to. Setting one changes the operation."""

    def __init__(self, op: Operation) -> None:
        """Take the operation."""
        self._op = op

    @overload
    def __getitem__(self, idx: int) -> Block: ...
    @overload
    def __getitem__(self, idx: slice) -> Sequence[Block]: ...
    def __getitem__(self, idx: Any) -> Any:
        """Give one block, or some."""
        return self._op._get_successors()[idx]

    def __setitem__(self, idx: int, successor: Block) -> None:
        """Let the operation jump to another block."""
        blocks = list(self._op._get_successors())
        blocks[idx] = successor
        self._op._set_successors(blocks)

    def __len__(self) -> int:
        """Count the blocks."""
        return len(self._op._get_successors())

    def __eq__(self, other: object) -> bool:
        """Tell whether both are the same blocks."""
        return isinstance(other, OpSuccessors) and tuple(self) == tuple(other)

    def __hash__(self) -> int:
        """Hash the blocks."""
        return hash(tuple(self))


# ---- Operations ---------------------------------------------------------------------------------


class Operation(_native.Operation, _IRNode):
    """An operation. Each subclass stands for one kind, and says which by its `name`."""

    name: ClassVar[str]
    traits: ClassVar[OpTraits]

    def __init__(
        self,
        *,
        operands: Sequence[SSAValue] = (),
        result_types: Sequence[Attribute] = (),
        properties: Mapping[str, Attribute] = {},
        attributes: Mapping[str, Attribute] = {},
        location: LocationAttr | None = None,
        successors: Sequence[Block] = (),
        regions: Sequence[Region] = (),
    ) -> None:
        """Make an operation that is in no block yet."""
        self._make(
            self._kind(),
            operands,
            result_types,
            properties,
            attributes,
            location,
            successors,
            regions,
        )
        self.__post_init__()

    def __post_init__(self) -> None:
        """Do what a subclass wants done with each new operation."""

    @classmethod
    def _kind(cls) -> int:
        """Give the number by which Rust knows this kind of operation."""
        kind = cls.__dict__.get("_kind_number")
        if kind is None:
            kind = cls._declare()
            type.__setattr__(cls, "_kind_number", kind)
        return kind

    @classmethod
    def _declare(cls) -> int:
        """Tell Rust about this kind of operation."""
        return _native.bare_kind(cls, cls.name, cls.verify_ is not Operation.verify_)

    @classmethod
    def parse(cls, parser: Parser) -> Self:
        """Read what follows the name of the operation, in a syntax of the class's own."""
        parser.raise_error(f"Operation {cls.name} does not have a custom format.")

    def print(self, printer: Printer) -> None:
        """Write what follows the name of the operation, in a syntax of the class's own."""
        printer.print_op_with_default_format(self)

    @classmethod
    def create(
        cls,
        *,
        operands: Sequence[SSAValue] = (),
        result_types: Sequence[Attribute] = (),
        properties: Mapping[str, Attribute] = {},
        attributes: Mapping[str, Attribute] = {},
        location: LocationAttr | None = None,
        successors: Sequence[Block] = (),
        regions: Sequence[Region] = (),
    ) -> Self:
        """Make an operation from all its parts, whatever the constructor of the class takes."""
        op = cls.__new__(cls)
        Operation.__init__(
            op,
            operands=operands,
            result_types=result_types,
            properties=properties,
            attributes=attributes,
            location=location,
            successors=successors,
            regions=regions,
        )
        return op

    # ---- Its parts ------------------------------------------------------------------------------

    @property
    def parent_node(self) -> IRNode | None:
        """The block that it is in."""
        return self.parent

    @property
    def operand_uses(self) -> Sequence[Use[SSAValue]]:
        """Its operands, as uses of the values. This follows what the operation has."""
        return _OwnUses(self, is_block=False)

    @property
    def successors(self) -> OpSuccessors:
        """The blocks that it can jump to."""
        return OpSuccessors(self)

    @successors.setter
    def successors(self, new: Sequence[Block]) -> None:
        self._set_successors(new)

    @property
    def successor_uses(self) -> Sequence[Use[Block]]:
        """The blocks that it can jump to, as uses of them. This follows what the operation has."""
        return _OwnUses(self, is_block=True)

    def set_properties(self, properties: Mapping[str, Attribute]) -> None:
        """Set all properties."""
        self.properties = properties

    def set_attributes(self, attributes: Mapping[str, Attribute]) -> None:
        """Set all attributes that aren't properties."""
        self.attributes = attributes

    def get_attr_or_prop(self, name: str) -> Attribute | None:
        """Give the property with a name, or else the attribute, if there is one."""
        found = self.properties.get(name)
        return self.attributes.get(name) if found is None else found

    def get_region_index(self, region: Region) -> int:
        """Give the place of a region among those of the operation."""
        if region.parent is not self:
            raise ValueError("Region is not attached to the operation.")
        return self.regions.index(region)

    def detach_region(self, region: int | Region) -> Region:
        """Take a region away from the operation, and keep it."""
        index = self.get_region_index(region) if isinstance(region, Region) else region
        return self._detach_region_at(range(len(self.regions))[index])

    # ---- Walking --------------------------------------------------------------------------------

    def walk(self, *, reverse: bool = False, region_first: bool = False) -> Iterator[Operation]:
        """Go through the operation and all inside it.

        The next operation is found before one is given, so that one can be moved, erased or
        replaced in the loop. Erasing the one that comes next raises an error in the next step.
        """
        return _native.Walk(self, reverse, region_first)

    def walk_blocks(self, *, reverse: bool = False) -> Iterator[Block]:
        """Go through all blocks inside the operation."""
        for region in reversed(self.regions) if reverse else self.regions:
            for block in reversed(region.blocks) if reverse else region.blocks:
                yield from block.walk_blocks(reverse=reverse)

    # ---- Checking -------------------------------------------------------------------------------

    def verify(self, verify_nested_ops: bool = True) -> None:
        """Raise a `VerifyException` if the operation, or anything inside it, isn't right."""
        self._check(nested=verify_nested_ops)
        for op in self._checked_in_python() if verify_nested_ops else (self,):
            try:
                op.verify_()
            except VerifyException as err:
                op.emit_error(f"Operation does not verify: {err}", err)

    def verify_(self) -> None:
        """Check what the declaration of the operation can't say. Subclasses add this."""

    def emit_error(self, message: str, underlying_error: Exception) -> NoReturn:
        """Raise an error of the same class that says where the operation is, and shows it."""
        raise type(underlying_error)(self._error_text(message)) from underlying_error

    # ---- Copying and erasing --------------------------------------------------------------------

    def clone_without_regions(
        self,
        value_mapper: dict[SSAValue, SSAValue] | None = None,
        block_mapper: dict[Block, Block] | None = None,
        *,
        clone_name_hints: bool = True,
        clone_operands: bool = True,
    ) -> Self:
        """Copy the operation, with empty regions in place of its own."""
        values = {} if value_mapper is None else value_mapper
        blocks = {} if block_mapper is None else block_mapper
        copy = self.create(
            operands=[values.get(v, v) for v in self.operands] if clone_operands else (),
            result_types=self.result_types,
            attributes=self.attributes,
            properties=self.properties,
            location=self.location,
            successors=[blocks.get(block, block) for block in self.successors],
            regions=[Region() for _ in self.regions],
        )
        for old, new in zip(self.results, copy.results, strict=True):
            values[old] = new
            if clone_name_hints:
                new.name_hint = old.name_hint
        return copy

    def clone(
        self,
        value_mapper: dict[SSAValue, SSAValue] | None = None,
        block_mapper: dict[Block, Block] | None = None,
        *,
        clone_name_hints: bool = True,
        clone_operands: bool = True,
    ) -> Self:
        """Copy the operation with all inside it.

        The dictionaries say which values and blocks stand for others in the copy, and learn those
        that were copied. The copy of a module or a function is not made before one of them changes.
        """
        copy = cast("Self", self._copy(value_mapper, block_mapper, clone_name_hints))
        if not clone_operands:
            _drop_operands(copy.walk())
        return copy

    def drop_all_references(self) -> None:
        """Let it and all inside it use no values and jump to no blocks any more."""
        _drop_references(self.walk())

    def erase(self, safe_erase: bool = True, drop_references: bool = True) -> None:  # noqa: ARG002
        """Erase the operation with all inside it. It has to be out of its block.

        If something still uses a result, that is an error, or with `safe_erase=False` it uses an
        `ErasedSSAValue` from then on. `drop_references` is only there because xDSL has it.
        """
        assert self.parent is None, (
            "Operation with parents should first be detached before erasure."
        )
        self._erase(safe_erase)

    def _erase(self, safe_erase: bool) -> None:
        for result in self.results:
            result.erase(safe_erase=safe_erase)
        self._forget()

    # ---- Traits ---------------------------------------------------------------------------------

    @classmethod
    def has_trait(
        cls,
        trait: type[OpTrait] | OpTrait,
        *,
        value_if_unregistered: bool = True,  # noqa: ARG003 - for unregistered operations
    ) -> bool:
        """Tell whether every operation of this kind has a trait."""
        return cls.get_trait(trait) is not None

    @classmethod
    def get_trait(cls, trait: type[OpTraitInvT] | OpTraitInvT) -> OpTraitInvT | None:
        """Give a trait by its class or by its value."""
        if isinstance(trait, type):
            of_class = cls.get_traits_of_type(cast("type[OpTraitInvT]", trait))
            return next(iter(of_class), None)
        return next((t for t in cls.get_traits_of_type(type(trait)) if t == trait), None)

    @classmethod
    def get_traits_of_type(cls, trait_type: type[OpTraitInvT]) -> list[OpTraitInvT]:
        """Give all traits of a class."""
        return [t for t in cls.traits if isinstance(t, trait_type)]

    @classmethod
    def dialect_name(cls) -> str:
        """Give the first part of the name."""
        return Dialect.split_name(cls.name)[0]

    # ---- Comparing and showing ------------------------------------------------------------------

    def is_structurally_equivalent(
        self, other: IRNode, context: dict[Any, Any] | None = None
    ) -> bool:
        """Tell whether both are the same but for being two.

        The dictionary says which blocks and values around them stand for others, and learns those
        inside.
        """
        known = {} if context is None else context
        if not isinstance(other, Operation) or not self._has_same_parts(other, known):
            return False
        pairs = zip(self.regions, other.regions, strict=True)
        if not all(mine.is_structurally_equivalent(theirs, known) for mine, theirs in pairs):
            return False
        known.update(zip(self.results, other.results, strict=True))
        return True

    def _has_same_parts(self, other: Operation, known: dict[Any, Any]) -> bool:
        """Compare all but the regions, of which only the number has to be the same."""
        return (
            (self.parent is None or other.parent is None or known.get(self.parent) is other.parent)
            and self._full_name == other._full_name
            and self.result_types == other.result_types
            and self.attributes == other.attributes
            and self.properties == other.properties
            and len(self.regions) == len(other.regions)
            and [known.get(v, v) for v in self.operands] == list(other.operands)
            and [known.get(b, b) for b in self.successors] == list(other.successors)
        )

    def __repr__(self) -> str:
        """Show the parts of the operation for someone who looks for a mistake."""
        return (
            f"<{type(self).__name__} {id(self)}("
            f"operands=[{_short(self.operands)}], "
            f"results=[{_short(self.results)}], "
            f"successors=[{_short(self.successors)}], "
            f"properties={self.properties!r}, "
            f"attributes={self.attributes!r}, "
            f"regions=[{_short(self.regions)}], "
            f"parent={_short([self.parent])}, "
            f"_next_op={_short([self.next_op])}, "
            f"_prev_op={_short([self.prev_op])}"
            ")>"
        )

    def __str__(self) -> str:
        """Give the text of the operation."""
        return self._text(_PLAIN)

    def __format__(self, format_spec: str, /) -> str:
        """Give the class and the text."""
        text = str(self)
        if "\n" in text:
            text = "\n".join("\t" + line for line in text.splitlines())
            text = f"\n{text}\n"
        return f"{type(self).__qualname__}({text})"


_PLAIN = _native.Style(generic=False, locations=False)


def _short(things: Iterable[object]) -> str:
    """Show things by their class and number only."""
    show = (repr(it) if it is None else f"<{type(it).__name__} {id(it)}>" for it in things)
    return ", ".join(show)


def _drop_operands(ops: Iterable[Operation]) -> None:
    for op in ops:
        op.set_operands(())


def _drop_references(ops: Iterable[Operation]) -> None:
    for op in ops:
        op.set_operands(())
        op._set_successors(())


@dataclass(frozen=True, eq=False)
class _OwnUses(Sequence[Any]):
    """The operands of an operation, or the blocks that it can jump to, as uses."""

    op: Operation
    is_block: bool

    def _all(self) -> tuple[Any, ...]:
        count = len(self.op.successors if self.is_block else self.op.operands)
        return tuple(Use(self.op, index, is_block=self.is_block) for index in range(count))

    def __len__(self) -> int:
        """Give how many there are."""
        return len(self._all())

    def __getitem__(self, index: Any) -> Any:  # noqa: ANN401 - an index or a slice
        """Give one or several."""
        return self._all()[index]

    def __eq__(self, other: object) -> bool:
        """Tell whether both are the same uses. A tuple of them will do."""
        return isinstance(other, _OwnUses | tuple) and self._all() == tuple(other)

    __hash__ = None


# ---- Blocks -------------------------------------------------------------------------------------


@dataclass
class BlockOps(Reversible[Operation], Iterable[Operation]):
    """The operations of a block.

    In a loop, the next one is found before one is given, so that one can be moved or erased.
    """

    block: Block

    def __iter__(self) -> Iterator[Operation]:
        """Go through the operations."""
        return _native.Siblings(self.block.first_op, False)

    def __reversed__(self) -> Iterator[Operation]:
        """Go through the operations from the last one."""
        return _native.Siblings(self.block.last_op, True)

    def __len__(self) -> int:
        """Count the operations."""
        return self.block._op_count()

    def __bool__(self) -> bool:
        """Tell whether there are any."""
        return not self.block.is_empty

    @property
    def first(self) -> Operation | None:
        """The first operation."""
        return self.block.first_op

    @property
    def last(self) -> Operation | None:
        """The last operation."""
        return self.block.last_op


class Block(_native.Block, _IRNode):
    """A list of operations that run one after another, and the values it is given."""

    def __init__(
        self, ops: Iterable[Operation] = (), *, arg_types: Iterable[Attribute] = ()
    ) -> None:
        """Make a block that is in no region yet."""
        self._make(arg_types)
        self.add_ops(ops)

    # ---- Where it is, and what is in it ---------------------------------------------------------

    @property
    def parent_node(self) -> IRNode | None:
        """The region that it is in."""
        return self.parent

    def parent_region(self) -> Region | None:
        """Give the region that it is in."""
        return self.parent

    def parent_op(self) -> Operation | None:
        """Give the operation around it."""
        region = self.parent
        return None if region is None else region.parent

    def parent_block(self) -> Block | None:
        """Give the block around it."""
        op = self.parent_op()
        return None if op is None else op.parent

    @property
    def ops(self) -> BlockOps:
        """The operations directly in it."""
        return BlockOps(self)

    def predecessors(self) -> tuple[Block, ...]:
        """Give the blocks that can jump to it, one for each jump."""
        blocks = (use.operation.parent_block() for use in self.uses)
        return tuple(block for block in blocks if block is not None)

    def has_one_use(self) -> bool:
        """Tell whether exactly one jump goes to it."""
        return self.uses.get_length() == 1

    def has_more_than_one_use(self) -> bool:
        """Tell whether two or more jumps go to it."""
        return self.uses.get_length() > 1

    def get_unique_use(self) -> Use[Block] | None:
        """Give the only jump to it, if there is exactly one."""
        return self.first_use if self.has_one_use() else None

    def get_user_of_unique_use(self) -> Operation | None:
        """Give the operation of the only jump to it, if there is exactly one."""
        use = self.get_unique_use()
        return None if use is None else use.operation

    def get_operation_index(self, op: Operation) -> int:
        """Give the place of an operation in the block."""
        if op.parent is not self:
            raise ValueError("Operation is not a child of the block.")
        return next(index for index, other in enumerate(self.ops) if other is op)

    def find_ancestor_op_in_block(self, op: Operation) -> Operation | None:
        """Give the operation directly in this block that is another one, or is around it."""
        around: Operation | None = op
        while around is not None and around.parent is not self:
            around = around.parent_op()
        return around

    # ---- Changing it ----------------------------------------------------------------------------

    def erase_arg(self, arg: BlockArgument, safe_erase: bool = True) -> None:
        """Take an argument away. What still uses it is an error, unless `safe_erase` is false."""
        if arg.block is not self:
            raise ValueError("Attempting to delete an argument of the wrong block")
        arg.erase(safe_erase=safe_erase)
        self._drop_arg(arg.index)

    def add_op(self, operation: Operation) -> None:
        """Put an operation at the end."""
        self._put_op(operation, None)

    def add_ops(self, ops: Iterable[Operation]) -> None:
        """Put operations at the end."""
        for op in ops:
            self._put_op(op, None)

    def insert_op_before(self, new_op: Operation, existing_op: Operation) -> None:
        """Put an operation before another one."""
        if existing_op.parent is not self:
            raise ValueError("Can't insert operation before operation not in current block")
        self._put_op(new_op, existing_op)

    def insert_op_after(self, new_op: Operation, existing_op: Operation) -> None:
        """Put an operation after another one."""
        if existing_op.parent is not self:
            raise ValueError("Can't insert operation after operation not in this block.")
        self._put_op(new_op, existing_op.next_op)

    def insert_ops_before(self, ops: Sequence[Operation], existing_op: Operation) -> None:
        """Put operations before another one."""
        for op in ops:
            self.insert_op_before(op, existing_op)

    def insert_ops_after(self, ops: Sequence[Operation], existing_op: Operation) -> None:
        """Put operations after another one."""
        for op in ops:
            self.insert_op_after(op, existing_op)
            existing_op = op

    def split_before(self, b_first: Operation, *, arg_types: Iterable[Attribute] = ()) -> Block:
        """Move an operation and all after it to a new block, which comes next."""
        if b_first.parent is not self:
            raise ValueError("Cannot split block on operation outside of the block.")
        if self.parent is None:
            raise ValueError("Cannot split block with no parent.")
        new = self._split_at(b_first)
        for index, arg_type in enumerate(arg_types):
            new.insert_arg(arg_type, index)
        return new

    def detach_op(self, op: Operation) -> Operation:
        """Take an operation out of the block, and keep it."""
        if op.parent is not self:
            raise ValueError("Cannot detach operation from a different block.")
        op.detach()
        return op

    def erase_op(self, op: Operation, safe_erase: bool = True) -> None:
        """Erase an operation of the block. See `Operation.erase`."""
        if op.parent is not self:
            raise ValueError("Cannot erase operation from a different block.")
        op._erase(safe_erase)

    def drop_all_references(self) -> None:
        """Let all operations in it use no values and jump to no blocks any more."""
        _drop_references(self.walk())

    def erase(self, safe_erase: bool = True) -> None:
        """Erase the block with all in it. It has to be out of its region."""
        assert self.parent is None, "Blocks with parents should first be detached before erasure."
        self._forget(safe_erase)

    # ---- Walking, checking and comparing --------------------------------------------------------

    def walk(self, *, reverse: bool = False, region_first: bool = False) -> Iterator[Operation]:
        """Go through all operations in the block and inside them. See `Operation.walk`."""
        return _native.Walk(self, reverse, region_first)

    def walk_blocks(self, *, reverse: bool = False) -> Iterator[Block]:
        """Go through the block and all blocks inside it."""
        if not reverse:
            yield self
        for op in reversed(self.ops) if reverse else self.ops:
            yield from op.walk_blocks(reverse=reverse)
        if reverse:
            yield self

    def verify(self) -> None:
        """Raise a `VerifyException` if an operation in the block isn't right."""
        for op in self.ops:
            op.verify()

    def is_structurally_equivalent(
        self, other: IRNode, context: dict[Any, Any] | None = None
    ) -> bool:
        """Tell whether both are the same but for being two. See `Operation`."""
        known = {} if context is None else context
        if (
            not isinstance(other, Block)
            or self.arg_types != other.arg_types
            or len(self.ops) != len(other.ops)
        ):
            return False
        known[self] = other
        known.update(zip(self.args, other.args, strict=True))
        pairs = zip(self.ops, other.ops, strict=True)
        return all(mine.is_structurally_equivalent(theirs, known) for mine, theirs in pairs)

    def __repr__(self) -> str:
        """Show the arguments and the number of operations."""
        return f"<Block {id(self)}(_args={self.args!r}, num_ops={len(self.ops)})>"


# ---- Regions ------------------------------------------------------------------------------------


@dataclass
class RegionBlocks(Sequence[Block], Reversible[Block]):
    """The blocks of a region."""

    _region: Region

    def __iter__(self) -> Iterator[Block]:
        """Go through the blocks. The next one is found before one is given."""
        block = self._region.first_block
        while block is not None:
            block, given = block.next_block, block
            yield given

    def __reversed__(self) -> Iterator[Block]:
        """Go through the blocks from the last one."""
        block = self._region.last_block
        while block is not None:
            block, given = block.prev_block, block
            yield given

    @overload
    def __getitem__(self, idx: int) -> Block: ...
    @overload
    def __getitem__(self, idx: slice) -> Sequence[Block]: ...
    def __getitem__(self, idx: Any) -> Any:
        """Give one block, or some. This goes through all of them."""
        return tuple(self)[idx]

    def __len__(self) -> int:
        """Count the blocks."""
        return sum(1 for _ in self)

    def __bool__(self) -> bool:
        """Tell whether there are any."""
        return self._region.first_block is not None

    @property
    def first(self) -> Block | None:
        """The first block, where control enters."""
        return self._region.first_block

    @property
    def last(self) -> Block | None:
        """The last block."""
        return self._region.last_block


class Region(_native.Region, _IRNode):
    """Blocks that belong to an operation. Control enters the first one."""

    class DEFAULT:
        """Stands for a new region with one empty block, as the default of a parameter."""

    def __init__(self, blocks: Block | Iterable[Block] = ()) -> None:
        """Make a region that belongs to no operation yet."""
        self._make()
        self.add_block(blocks)

    # ---- Where it is, and what is in it ---------------------------------------------------------

    @property
    def parent_node(self) -> IRNode | None:
        """The operation that holds it."""
        return self.parent

    def parent_op(self) -> Operation | None:
        """Give the operation that holds it."""
        return self.parent

    def parent_block(self) -> Block | None:
        """Give the block around it."""
        op = self.parent
        return None if op is None else op.parent

    def parent_region(self) -> Region | None:
        """Give the region around it."""
        block = self.parent_block()
        return None if block is None else block.parent

    @property
    def blocks(self) -> RegionBlocks:
        """Its blocks."""
        return RegionBlocks(self)

    @property
    def block(self) -> Block:
        """Its only block. It is an error if there are more or none."""
        first = self.first_block
        if first is None or first is not self.last_block:
            raise ValueError(
                "'block' property of Region class is only available for single-block regions."
            )
        return first

    @property
    def ops(self) -> BlockOps:
        """The operations of its only block. It is an error if there are more blocks or none."""
        first = self.first_block
        if first is None or first is not self.last_block:
            raise ValueError(
                "'ops' property of Region class is only available for single-block regions."
            )
        return first.ops

    @property
    def op(self) -> Operation:
        """Its only operation. It is an error if there are more or none."""
        first = self.first_block
        if first is not None and first is self.last_block:
            op = first.first_op
            if op is not None and op is first.last_op:
                return op
        raise ValueError(
            "'op' property of Region class is only available "
            "for single-operation single-block regions."
        )

    def get_block_index(self, block: Block) -> int:
        """Give the place of a block in the region."""
        self._check_child(block)
        return next(index for index, other in enumerate(self.blocks) if other is block)

    def _check_child(self, block: Block) -> None:
        if block.parent is not self:
            raise ValueError("Block is not a child of the region.")

    def find_ancestor_block_in_region(self, block: Block) -> Block | None:
        """Give the block directly in this region that is another one, or is around it."""
        around: Block | None = block
        while around is not None and around.parent is not self:
            around = around.parent_block()
        return around

    # ---- Changing it ----------------------------------------------------------------------------

    def _put(self, blocks: Block | Iterable[Block], before: Block | None) -> None:
        for block in (blocks,) if isinstance(blocks, Block) else blocks:
            self._put_block(block, before)

    def add_block(self, block: Block | Iterable[Block]) -> None:
        """Put one or more blocks at the end."""
        self._put(block, None)

    def insert_block_before(self, block: Block | Iterable[Block], target: Block) -> None:
        """Put one or more blocks before another one."""
        if target.parent is not self:
            raise ValueError(
                "Cannot insert blocks before a block into a region that is not the target's parent"
            )
        self._put(block, target)

    def insert_block_after(self, block: Block | Iterable[Block], target: Block) -> None:
        """Put one or more blocks after another one."""
        self._put(block, target.next_block)

    def insert_block(self, blocks: Block | Iterable[Block], index: int) -> None:
        """Put one or more blocks at a place in the region."""
        self._put(blocks, self._block_at(index))

    def _block_at(self, index: int | None) -> Block | None:
        """Give the block at a place, or nothing for the place after the last one."""
        return None if index is None else (*self.blocks, None)[index]

    def detach_block(self, block: int | Block) -> Block:
        """Take a block out of the region, and keep it."""
        found = self._own_block(block)
        self._take_block(found)
        return found

    def erase_block(self, block: int | Block, safe_erase: bool = True) -> None:
        """Erase a block of the region. See `Block.erase`."""
        self._own_block(block)._forget(safe_erase)

    def _own_block(self, block: int | Block) -> Block:
        found = block if isinstance(block, Block) else self.blocks[block]
        self._check_child(found)
        return found

    def drop_all_references(self) -> None:
        """Let all operations in it use no values and jump to no blocks any more."""
        _drop_references(self.walk())

    def erase(self) -> None:
        """Erase all blocks. The region has to be away from its operation."""
        assert self.parent is None, "Regions with parents should first be detached before erasure."
        for block in reversed(self.blocks):
            self.erase_block(block, safe_erase=False)

    def move_blocks(self, region: Region) -> None:
        """Move all blocks to the end of another region."""
        if region is self:
            raise ValueError("Cannot move region into itself.")
        self._move_to(region, None)

    def move_blocks_before(self, target: Block) -> None:
        """Move all blocks to the region of a block, before it."""
        region = target.parent
        if region is self:
            raise ValueError("Cannot move region into itself.")
        if region is None:
            raise ValueError("Cannot inline region before a block with no parent")
        self._move_to(region, target)

    # ---- Copying --------------------------------------------------------------------------------

    def clone(self) -> Region:
        """Copy the region with all in it."""
        copy = Region()
        self.clone_into(copy)
        return copy

    def clone_into(
        self,
        dest: Region,
        insert_index: int | None = None,
        value_mapper: dict[SSAValue, SSAValue] | None = None,
        block_mapper: dict[Block, Block] | None = None,
        *,
        clone_name_hints: bool = True,
        clone_operands: bool = True,
    ) -> None:
        """Copy all blocks to a place in another region. See `Operation.clone`."""
        assert dest is not self
        blocks = {} if block_mapper is None and not clone_operands else block_mapper
        before = dest._block_at(insert_index)
        self._copy_to(dest, before, value_mapper, blocks, clone_name_hints)
        if blocks is not None and not clone_operands:
            _drop_operands(chain.from_iterable(blocks[block].walk() for block in self.blocks))

    # ---- Walking, checking and comparing --------------------------------------------------------

    def walk(self, *, reverse: bool = False, region_first: bool = False) -> Iterator[Operation]:
        """Go through all operations in the region and inside them. See `Operation.walk`."""
        return _native.Walk(self, reverse, region_first)

    def verify(self) -> None:
        """Raise a `VerifyException` if an operation in the region isn't right."""
        for block in self.blocks:
            block.verify()

    def is_structurally_equivalent(
        self, other: IRNode, context: dict[Any, Any] | None = None
    ) -> bool:
        """Tell whether both are the same but for being two. See `Operation`."""
        known = {} if context is None else context
        if not isinstance(other, Region) or len(self.blocks) != len(other.blocks):
            return False
        pairs = list(zip(self.blocks, other.blocks, strict=True))
        known.update(pairs)
        return all(mine.is_structurally_equivalent(theirs, known) for mine, theirs in pairs)

    def __repr__(self) -> str:
        """Show the blocks by their number only."""
        return f"Region(blocks=[{_short(self.blocks)}])"


OperandArg: TypeAlias = SSAValue[Any] | Use[SSAValue] | Operation
IRNode: TypeAlias = Operation | Region | Block
