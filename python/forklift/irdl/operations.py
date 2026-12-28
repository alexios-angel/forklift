# Ported from xDSL (849fa62), xdsl/irdl/operations.py. See NOTICE.

from __future__ import annotations

from abc import ABC
from collections.abc import Callable, Mapping, Sequence
from dataclasses import dataclass, field, replace
from enum import Enum
from types import FunctionType
from typing import (
    TYPE_CHECKING,
    Any,
    ClassVar,
    Generic,
    Literal,
    Self,
    TypeAlias,
    assert_never,
    cast,
    overload,
)

from typing_extensions import TypeVar

from forklift import _native, ir, traits
from forklift.traits import OpTrait
from forklift.utils.classvar import is_const_classvar
from forklift.utils.exceptions import ParseError, PyRDLOpDefinitionError, VerifyException
from forklift.utils.hints import (
    PropertyType,
    get_type_var_mapping_with_defaults,
    isa,
)

from .attributes import (
    IRDLAttrConstraint,
    irdl_to_attr_constraint,
    range_constr_coercion,
    single_range_constr_coercion,
)
from .constraints import (
    AnyRange,
    AttrConstraint,
    IntConstraint,
    RangeConstraint,
    VerificationContext,
)

if TYPE_CHECKING:
    from forklift.irdl.declarative_assembly_format import CustomDirective
    from forklift.parser import Parser
    from forklift.printer import Printer

# pyright: reportMissingParameterType=false, reportUnknownParameterType=false


#   ___                       _   _
#  / _ \ _ __   ___ _ __ __ _| |_(_) ___  _ __
# | | | | '_ \ / _ \ '__/ _` | __| |/ _ \| '_ \
# | |_| | |_) |  __/ | | (_| | |_| | (_) | | | |
#  \___/| .__/ \___|_|  \__,_|\__|_|\___/|_| |_|
#       |_|

IRDLOperationInvT = TypeVar("IRDLOperationInvT", bound="IRDLOperation")
IRDLOperationCovT = TypeVar("IRDLOperationCovT", bound="IRDLOperation", covariant=True)
IRDLOperationContrT = TypeVar("IRDLOperationContrT", bound="IRDLOperation", contravariant=True)


@dataclass(init=False, repr=False)
class IRDLOperation(ir.Operation):
    assembly_format: ClassVar[str | None] = None
    custom_directives: ClassVar[tuple[type[CustomDirective], ...]] = ()

    def __init__(
        self: IRDLOperation,
        *,
        operands: (Sequence[ir.OperandArg | Sequence[ir.OperandArg] | None] | None) = None,
        result_types: Sequence[ir.Attribute | Sequence[ir.Attribute] | None] | None = None,
        properties: Mapping[str, ir.Attribute | None] | None = None,
        attributes: Mapping[str, ir.Attribute | None] | None = None,
        successors: Sequence[ir.Block | Sequence[ir.Block] | None] | None = None,
        regions: (
            Sequence[
                ir.Region
                | Sequence[ir.Operation]
                | Sequence[ir.Block]
                | Sequence[ir.Region | Sequence[ir.Operation] | Sequence[ir.Block]]
                | None
            ]
            | None
        ) = None,
    ):
        if self._build(operands, result_types, properties, attributes, successors, regions):
            return
        # Something about it isn't as usual. This says what is wrong, or finds out what it means.
        irdl_op_init(
            self,
            type(self).get_irdl_definition(),
            operands=operands or (),
            result_types=result_types or (),
            properties=properties or {},
            attributes=attributes or {},
            successors=successors or (),
            regions=regions or (),
        )

    @classmethod
    def _plan(
        cls,
    ) -> tuple[int, _native.Places, _native.Places, _native.Places, _native.Places]:
        """Tell Rust what the constructor has to know."""
        op_def = cls.get_irdl_definition()
        operands, results, regions, successors = (_places(op_def, of) for of in VarIRConstruct)
        return cls._kind(), operands, results, regions, successors

    @classmethod
    def _declare(cls) -> int:
        op_def = cls.get_irdl_definition()
        defaults = [
            (name, attr_def.default_value)
            for name, attr_def in (op_def.properties | op_def.attributes).items()
            if attr_def.default_value is not None and not isinstance(attr_def, OptionalDef)
        ]
        traits = [_trait_name(trait) for trait in op_def.traits]
        reads, writes = _own_syntax(cls)
        return _native.declare_operation(
            cls,
            cls.name,
            list(op_def.properties),
            defaults,
            traits,
            reads=reads,
            writes=writes,
        )

    @classmethod
    def build(
        cls,
        *,
        operands: (Sequence[ir.OperandArg | Sequence[ir.OperandArg] | None] | None) = None,
        result_types: Sequence[ir.Attribute | Sequence[ir.Attribute] | None] | None = None,
        attributes: Mapping[str, ir.Attribute | None] | None = None,
        properties: Mapping[str, ir.Attribute | None] | None = None,
        successors: Sequence[ir.Block | Sequence[ir.Block] | None] | None = None,
        regions: (
            Sequence[
                ir.Region
                | Sequence[ir.Operation]
                | Sequence[ir.Block]
                | Sequence[ir.Region | Sequence[ir.Operation] | Sequence[ir.Block]]
                | None
            ]
            | None
        ) = None,
    ) -> Self:
        """Create a new operation using builders."""
        op = cls.__new__(cls)
        IRDLOperation.__init__(
            op,
            operands=operands,
            result_types=result_types,
            properties=properties,
            attributes=attributes,
            successors=successors,
            regions=regions,
        )
        return op

    @classmethod
    def get_irdl_definition(cls) -> OpDef:
        """Get the IRDL operation definition."""
        raise NotImplementedError(f"{cls.__name__} was not declared with irdl_op_definition")

    def __eq__(self, other: object) -> bool:
        return self is other

    def __hash__(self) -> int:
        return id(self)


def _own_syntax(cls: type[ir.Operation]) -> tuple[bool, bool]:
    """Tell whether a class reads what follows the operation's name, and whether it writes it."""
    # Someone can write a `parse` that isn't a class method. That counts as one of its own too.
    reads = getattr(cls.parse, "__func__", None) is not ir.Operation.parse.__func__
    return reads, cls.print is not ir.Operation.print


_TRAIT_NAMES: dict[type[OpTrait], str] = {
    traits.IsTerminator: "Terminator",
    # Rust would ask for the name of an `OptionalSymbolOpInterface`, so that one is checked here.
    traits.SymbolOpInterface: "Symbol",
    traits.RecursiveMemoryEffect: "RecursiveMemoryEffects",
}


def _trait_name(trait: OpTrait) -> str:
    """The name that Rust has for a trait, if it knows it."""
    return _TRAIT_NAMES.get(type(trait), type(trait).__name__)


@dataclass
class IRDLOption(ABC):
    """Additional option used in IRDL."""


@dataclass
class AttrSizedSegments(IRDLOption, ABC):
    """
    Expect an attribute on the operation that contains the segment sizes of the
    operand, result, region, or successor lists.
    For instance, the list `[a, b, c, d]` with segment sizes `[1, 3]` will result
    in the `[a], [b, c, d]` lists.
    The attribute must be a dense array of `i32`, its lenght must be equal to the
    number of segments (e.g. the number of operand definitions), and its sum must
    be equal to the number of elements in the list (e.g. the number of operands).
    """

    attribute_name: ClassVar[str]
    as_property: bool = False
    """Name of the attribute containing the segment sizes."""

    def container(self, op: ir.Operation) -> dict[str, ir.Attribute]:
        if self.as_property:
            return op.properties
        else:
            return op.attributes


@dataclass
class AttrSizedOperandSegments(AttrSizedSegments):
    """
    Expect an attribute on the operation that contains the sizes of the operand
    definitions.
    See `AttrSizedSegments` for more information.
    """

    attribute_name = "operandSegmentSizes"
    """Name of the attribute containing the variadic operand sizes."""


@dataclass
class AttrSizedResultSegments(AttrSizedSegments):
    """
    Expect an attribute on the operation that contains the sizes of the result
    definitions.
    See `AttrSizedSegments` for more information.
    """

    attribute_name = "resultSegmentSizes"
    """Name of the attribute containing the variadic result sizes."""


@dataclass
class AttrSizedRegionSegments(AttrSizedSegments):
    """
    Expect an attribute on the operation that contains the sizes of the region
    definitions.
    See `AttrSizedSegments` for more information.
    """

    attribute_name = "regionSegmentSizes"
    """Name of the attribute containing the variadic region sizes."""


@dataclass
class AttrSizedSuccessorSegments(AttrSizedSegments):
    """
    Expect an attribute on the operation that contains the sizes of the successor
    definitions.
    See `AttrSizedSegments` for more information.
    """

    attribute_name = "successorSegmentSizes"
    """Name of the attribute containing the variadic successor sizes."""


class SameVariadicSize(IRDLOption):
    """
    All variadic definitions should have the same size.
    """


class SameVariadicResultSize(SameVariadicSize):
    """
    All variadic results should have the same size.
    """


class SameVariadicOperandSize(SameVariadicSize):
    """
    All variadic operands should have the same size.
    """


class SameVariadicRegionSize(SameVariadicSize):
    """
    All variadic regions should have the same size.
    """


class SameVariadicSuccessorSize(SameVariadicSize):
    """
    All variadic successors should have the same size.
    """


@dataclass
class ParsePropInAttrDict(IRDLOption):
    """
    Allows properties to be omitted from the assembly format, causing them
    to be parsed as part of the attribute dictionary.
    This should only be used to ensure MLIR compatibility, it is otherwise
    bad design to use it.
    """


@dataclass(frozen=True)
class OperandOrResultDef(ABC):
    """An operand or a result definition. Should not be used directly."""


@dataclass(frozen=True)
class VariadicDef(OperandOrResultDef):
    """A variadic operand or result definition. Should not be used directly."""


@dataclass(frozen=True)
class OptionalDef(VariadicDef):
    """An optional operand or result definition. Should not be used directly."""


@dataclass(frozen=True)
class OperandDef(OperandOrResultDef):
    """An IRDL operand definition."""

    constr: RangeConstraint
    """The operand constraint."""


Operand: TypeAlias = ir.SSAValue


@dataclass(frozen=True)
class VarOperandDef(OperandDef, VariadicDef):
    """An IRDL variadic operand definition."""


VarOperand = ir.SSAValues[ir.SSAValue[ir.AttributeCovT]]


@dataclass(frozen=True)
class OptOperandDef(VarOperandDef, OptionalDef):
    """An IRDL optional operand definition."""


OptOperand: TypeAlias = ir.SSAValue | None


@dataclass(frozen=True)
class ResultDef(OperandOrResultDef):
    """An IRDL result definition."""

    constr: RangeConstraint
    """The result constraint."""


@dataclass(frozen=True)
class VarResultDef(ResultDef, VariadicDef):
    """An IRDL variadic result definition."""


VarOpResult = ir.SSAValues[ir.OpResult[ir.AttributeCovT]]


@dataclass(frozen=True)
class OptResultDef(VarResultDef, OptionalDef):
    """An IRDL optional result definition."""


OptOpResult: TypeAlias = ir.OpResult[ir.AttributeInvT] | None


@dataclass(frozen=True)
class RegionDef:
    """
    An IRDL region definition.
    """

    entry_args: RangeConstraint = field(default_factory=AnyRange)


@dataclass(frozen=True)
class VarRegionDef(RegionDef, VariadicDef):
    """An IRDL variadic region definition."""


@dataclass(frozen=True)
class OptRegionDef(RegionDef, OptionalDef):
    """An IRDL optional region definition."""


VarRegion: TypeAlias = tuple[ir.Region, ...]
OptRegion: TypeAlias = ir.Region | None


@dataclass(frozen=True)
class SingleBlockRegionDef(RegionDef):
    """An IRDL region definition that expects exactly one block."""


@dataclass(frozen=True)
class VarSingleBlockRegionDef(RegionDef, VariadicDef):
    """An IRDL variadic region definition that expects exactly one block."""


@dataclass(frozen=True)
class OptSingleBlockRegionDef(RegionDef, OptionalDef):
    """An IRDL optional region definition that expects exactly one block."""


@dataclass(frozen=True)
class AttrOrPropDef:
    """An IRDL attribute or property definition."""

    constr: AttrConstraint
    default_value: ir.Attribute | None = None
    ir_name: str | None = None
    """
    The name of the attribute or property in the IR,
    in case it is different from the field name.
    """


@dataclass(frozen=True)
class AttributeDef(AttrOrPropDef):
    """An IRDL attribute definition."""


@dataclass(frozen=True)
class OptAttributeDef(AttributeDef, OptionalDef):
    """An IRDL attribute definition for an optional attribute."""


@dataclass(frozen=True)
class PropertyDef(AttrOrPropDef):
    """An IRDL property definition."""


@dataclass(frozen=True)
class OptPropertyDef(PropertyDef, OptionalDef):
    """An IRDL property definition for an optional property."""


@dataclass(frozen=True)
class SuccessorDef:
    """An IRDL successor definition."""


@dataclass(frozen=True)
class VarSuccessorDef(SuccessorDef, VariadicDef):
    """An IRDL variadic successor definition."""


@dataclass(frozen=True)
class OptSuccessorDef(SuccessorDef, OptionalDef):
    """An IRDL optional successor definition."""


Successor: TypeAlias = ir.Block
OptSuccessor: TypeAlias = ir.Block | None
VarSuccessor: TypeAlias = list[ir.Block]


def result_def(
    constraint: IRDLAttrConstraint[ir.AttributeInvT] = ir.Attribute,
    *,
    default: None = None,
    resolver: None = None,
    init: Literal[False] = False,
) -> ir.OpResult[ir.AttributeInvT]:
    """
    Defines a result of an operation.
    """
    return cast(
        ir.OpResult[ir.AttributeInvT],
        ResultDef(single_range_constr_coercion(constraint)),
    )


def var_result_def(
    constraint: (
        RangeConstraint[ir.AttributeInvT] | IRDLAttrConstraint[ir.AttributeInvT]
    ) = ir.Attribute,
    *,
    default: None = None,
    resolver: None = None,
    init: Literal[False] = False,
) -> VarOpResult[ir.AttributeInvT]:
    """
    Defines a variadic result of an operation.
    """
    return cast(
        VarOpResult[ir.AttributeInvT],
        VarResultDef(range_constr_coercion(constraint)),
    )


def opt_result_def(
    constraint: (
        RangeConstraint[ir.AttributeInvT] | IRDLAttrConstraint[ir.AttributeInvT]
    ) = ir.Attribute,
    *,
    default: None = None,
    resolver: None = None,
    init: Literal[False] = False,
) -> OptOpResult[ir.AttributeInvT]:
    """
    Defines an optional result of an operation.
    """
    return cast(OptOpResult[ir.AttributeInvT], OptResultDef(range_constr_coercion(constraint)))


def prop_def(
    constraint: IRDLAttrConstraint[ir.AttributeInvT] = ir.Attribute,
    default_value: ir.Attribute | None = None,
    *,
    prop_name: str | None = None,
    default: None = None,
    resolver: None = None,
    init: Literal[False] = False,
) -> ir.AttributeInvT:
    """Defines a property of an operation."""
    return cast(
        ir.AttributeInvT,
        PropertyDef(
            irdl_to_attr_constraint(constraint, allow_type_var=True),
            default_value,
            prop_name,
        ),
    )


@overload
def opt_prop_def(
    constraint: IRDLAttrConstraint[ir.AttributeInvT],
    default_value: ir.Attribute,
    *,
    prop_name: str | None = None,
    default: None = None,
    resolver: None = None,
    init: Literal[False] = False,
) -> ir.AttributeInvT: ...


@overload
def opt_prop_def(
    constraint: IRDLAttrConstraint[ir.AttributeInvT] = ir.Attribute,
    default_value: ir.Attribute | None = None,
    *,
    prop_name: str | None = None,
    default: None = None,
    resolver: None = None,
    init: Literal[False] = False,
) -> ir.AttributeInvT | None: ...


def opt_prop_def(
    constraint: IRDLAttrConstraint[ir.AttributeInvT] = ir.Attribute,
    default_value: ir.Attribute | None = None,
    *,
    prop_name: str | None = None,
    default: None = None,
    resolver: None = None,
    init: Literal[False] = False,
) -> ir.AttributeInvT | None:
    """Defines an optional property of an operation."""
    return cast(
        ir.AttributeInvT,
        OptPropertyDef(
            irdl_to_attr_constraint(constraint, allow_type_var=True),
            default_value,
            prop_name,
        ),
    )


def attr_def(
    constraint: IRDLAttrConstraint[ir.AttributeInvT] = ir.Attribute,
    default_value: ir.Attribute | None = None,
    *,
    attr_name: str | None = None,
    default: None = None,
    resolver: None = None,
    init: Literal[False] = False,
) -> ir.AttributeInvT:
    """
    Defines an attribute of an operation.
    """
    return cast(
        ir.AttributeInvT,
        AttributeDef(
            irdl_to_attr_constraint(constraint, allow_type_var=True),
            default_value,
            attr_name,
        ),
    )


@overload
def opt_attr_def(
    constraint: IRDLAttrConstraint[ir.AttributeInvT],
    default_value: ir.Attribute,
    *,
    attr_name: str | None = None,
    default: None = None,
    resolver: None = None,
    init: Literal[False] = False,
) -> ir.AttributeInvT: ...


@overload
def opt_attr_def(
    constraint: IRDLAttrConstraint[ir.AttributeInvT] = ir.Attribute,
    default_value: ir.Attribute | None = None,
    *,
    attr_name: str | None = None,
    default: None = None,
    resolver: None = None,
    init: Literal[False] = False,
) -> ir.AttributeInvT | None: ...


def opt_attr_def(
    constraint: IRDLAttrConstraint[ir.AttributeInvT] = ir.Attribute,
    default_value: ir.Attribute | None = None,
    *,
    attr_name: str | None = None,
    default: None = None,
    resolver: None = None,
    init: Literal[False] = False,
) -> ir.AttributeInvT | None:
    """
    Defines an optional attribute of an operation.
    """
    return cast(
        ir.AttributeInvT,
        OptAttributeDef(
            irdl_to_attr_constraint(constraint, allow_type_var=True),
            default_value,
            attr_name,
        ),
    )


def operand_def(
    constraint: IRDLAttrConstraint = ir.Attribute,
    *,
    default: None = None,
    resolver: None = None,
    init: Literal[False] = False,
) -> Operand:
    """
    Defines an operand of an operation.
    """
    return cast(
        Operand,
        OperandDef(single_range_constr_coercion(constraint)),
    )


def var_operand_def(
    constraint: RangeConstraint | IRDLAttrConstraint = ir.Attribute,
    *,
    default: None = None,
    resolver: None = None,
    init: Literal[False] = False,
) -> VarOperand:
    """
    Defines a variadic operand of an operation.
    """
    return cast(VarOperand, VarOperandDef(range_constr_coercion(constraint)))


def opt_operand_def(
    constraint: RangeConstraint | IRDLAttrConstraint = ir.Attribute,
    *,
    default: None = None,
    resolver: None = None,
    init: Literal[False] = False,
) -> OptOperand:
    """
    Defines an optional operand of an operation.
    """
    return cast(OptOperand, OptOperandDef(range_constr_coercion(constraint)))


def region_def(
    single_block: Literal["single_block"] | None = None,
    *,
    entry_args: RangeConstraint | IRDLAttrConstraint = AnyRange(),
    default: None = None,
    resolver: None = None,
    init: Literal[False] = False,
) -> ir.Region:
    """
    Defines a region of an operation.
    """
    cls = RegionDef if single_block is None else SingleBlockRegionDef

    return cast(
        ir.Region,
        cls(range_constr_coercion(entry_args)),
    )


def var_region_def(
    single_block: Literal["single_block"] | None = None,
    *,
    entry_args: RangeConstraint | IRDLAttrConstraint = AnyRange(),
    default: None = None,
    resolver: None = None,
    init: Literal[False] = False,
) -> VarRegion:
    """
    Defines a variadic region of an operation.
    """
    cls = VarRegionDef if single_block is None else VarSingleBlockRegionDef
    return cast(
        VarRegion,
        cls(range_constr_coercion(entry_args)),
    )


def opt_region_def(
    single_block: Literal["single_block"] | None = None,
    *,
    entry_args: RangeConstraint | IRDLAttrConstraint = AnyRange(),
    default: None = None,
    resolver: None = None,
    init: Literal[False] = False,
) -> OptRegion:
    """
    Defines an optional region of an operation.
    """
    cls = OptRegionDef if single_block is None else OptSingleBlockRegionDef
    return cast(
        OptRegion,
        cls(range_constr_coercion(entry_args)),
    )


def successor_def(
    *,
    default: None = None,
    resolver: None = None,
    init: Literal[False] = False,
) -> Successor:
    """
    Defines a successor of an operation.
    """
    return cast(Successor, SuccessorDef())


def var_successor_def(
    *,
    default: None = None,
    resolver: None = None,
    init: Literal[False] = False,
) -> VarSuccessor:
    """
    Defines a variadic successor of an operation.
    """
    return cast(VarSuccessor, VarSuccessorDef())


def opt_successor_def(
    *,
    default: None = None,
    resolver: None = None,
    init: Literal[False] = False,
) -> OptSuccessor:
    """
    Defines an optional successor of an operation.
    """
    return cast(OptSuccessor, OptSuccessorDef())


# traits


def traits_def(*traits: OpTrait):
    """
    Defines the traits of an operation.
    Note that `traits_def` from parent superclasses get included automatically.
    """
    return ir.OpTraits(lambda: traits)


def lazy_traits_def(future_traits: Callable[[], tuple[OpTrait, ...]]):
    """
    Defines the traits of an operation, in the case where any trait uses an operation
    that is not yet declared.
    """
    return ir.OpTraits(future_traits)


# Exclude `object`
_OPERATION_DICT_KEYS = {key for cls in ir.Operation.mro()[:-1] for key in cls.__dict__}


# What every operation has, in Rust: a declaration can't use these names for something else.
_RESERVED_FIELDS = frozenset({"results", "properties", "attributes", "regions"})


@dataclass(kw_only=True)
class OpDef:
    """The internal IRDL definition of an operation."""

    name: str = field(kw_only=False)
    operands: list[tuple[str, OperandDef]] = field(default_factory=list[tuple[str, OperandDef]])
    results: list[tuple[str, ResultDef]] = field(default_factory=list[tuple[str, ResultDef]])
    properties: dict[str, PropertyDef] = field(default_factory=dict[str, PropertyDef])
    attributes: dict[str, AttributeDef] = field(default_factory=dict[str, AttributeDef])
    regions: list[tuple[str, RegionDef]] = field(default_factory=list[tuple[str, RegionDef]])
    successors: list[tuple[str, SuccessorDef]] = field(
        default_factory=list[tuple[str, SuccessorDef]]
    )
    options: list[IRDLOption] = field(default_factory=list[IRDLOption])
    traits: ir.OpTraits = field(default_factory=lambda: traits_def())

    accessor_names: dict[str, tuple[str, Literal["attribute", "property"]]] = field(
        default_factory=dict[str, tuple[str, Literal["attribute", "property"]]]
    )
    """
    Mapping from the accessor name to the attribute or property name.
    In some cases, the attribute name is not a valid Python identifier,
    or is already used by the operation, so we need to use a different name.
    """
    assembly_format: str | None = field(default=None)
    custom_directives: dict[str, type[CustomDirective]] = field(default_factory=dict)

    @staticmethod
    def from_pyrdl(pyrdl_def: type[IRDLOperationInvT]) -> OpDef:
        """Decorator used on classes to define a new operation definition."""

        type_var_mapping: Mapping[TypeVar, AttrConstraint | IntConstraint] | None = None

        # If the operation inherit from `Generic`, this means that it specializes a
        # generic operation. Retrieve the mapping from `TypeVar` to pyrdl constraints.
        if issubclass(pyrdl_def, Generic):
            type_var_mapping = {
                k: irdl_to_attr_constraint(v)
                for k, v in get_type_var_mapping_with_defaults(pyrdl_def).items()
            }

        def wrong_field_exception(field_name: str) -> PyRDLOpDefinitionError:
            raise PyRDLOpDefinitionError(
                f"{pyrdl_def.__name__}.{field_name} is neither a function,"
                "operand, result, region, or attribute definition. "
                "Operands should be defined with type hints of "
                "operand_def(<Constraint>), results with "
                "result_def(<Constraint>), regions with "
                "region_def(), attributes with "
                "attr_def(<Constraint>), properties with prop_def(<Constraint>), "
                "and constants (indicated by uppercase field names) as ClassVar."
            )

        op_def = OpDef(pyrdl_def.name)

        # If an operation subclass overrides a superclass field, only keep the
        # definition of the subclass, with the exception of `traits`, which are
        # processed for all superclasses.
        field_names = set[str]()

        traits_defs: list[ir.OpTraits] = []

        # Get all fields of the class, including the parent classes
        for parent_cls in pyrdl_def.mro():
            # Do not collect fields from Generic, as Generic will not contain
            # IRDL definitions, and contains ClassVar fields that are not
            # allowed in IRDL definitions.
            if parent_cls == Generic:
                continue
            if parent_cls in ir.Operation.mro():
                continue

            clsdict = parent_cls.__dict__

            annotations = parent_cls.__annotations__

            for field_name in annotations:
                if field_name not in clsdict:
                    if is_const_classvar(
                        field_name, annotations[field_name], PyRDLOpDefinitionError
                    ):
                        continue
                    raise wrong_field_exception(field_name)

            for field_name in clsdict:
                if field_name in _RESERVED_FIELDS:
                    raise PyRDLOpDefinitionError(
                        f"{pyrdl_def.__name__}.{field_name} overrides a reserved field of Operation"
                    )
                if field_name in ("name", "assembly_format", "custom_directives"):
                    continue
                if field_name in _OPERATION_DICT_KEYS:
                    # Fields that are already in Operation (i.e. operands, results, ...)
                    continue
                if field_name in field_names:
                    # already registered value for field name
                    continue
                if field_name in annotations and is_const_classvar(
                    field_name, annotations[field_name], PyRDLOpDefinitionError
                ):
                    continue

                value = clsdict[field_name]

                # Check that all fields of the operation definition are either already
                # in Operation, or are class functions or methods.

                if field_name == "irdl_options":
                    if not isa(value, tuple[IRDLOption, ...]):
                        if not isinstance(value, tuple):
                            raise PyRDLOpDefinitionError(
                                f"All values `irdl_options` must be a `tuple`, got `{type(value).__name__}`."
                            )
                        raise PyRDLOpDefinitionError(
                            "All values in irdl_options should inherit IRDLOption"
                        )
                    op_def.options.extend(value)
                    for option in value:
                        if isinstance(option, AttrSizedSegments):
                            defs = op_def.properties if option.as_property else op_def.attributes
                            def_name = "property" if option.as_property else "attribute"
                            if option.attribute_name in defs:
                                raise PyRDLOpDefinitionError(
                                    f"pyrdl operation definition '{pyrdl_def.__name__}' "
                                    f"has a '{option.attribute_name}' {def_name}, which "
                                    "is incompatible with the "
                                    f"{option} option."
                                )
                            from forklift.dialects.builtin import DenseArrayBase

                            if option.as_property:
                                prop_def = PropertyDef(irdl_to_attr_constraint(DenseArrayBase))
                                op_def.properties[option.attribute_name] = prop_def
                            else:
                                attr_def = AttributeDef(irdl_to_attr_constraint(DenseArrayBase))
                                op_def.attributes[option.attribute_name] = attr_def
                    continue

                if field_name == "traits":
                    traits = value
                    if not isinstance(traits, ir.OpTraits):
                        raise PyRDLOpDefinitionError(
                            f"pyrdl operation definition '{pyrdl_def.__name__}' "
                            "traits field should be an instance of"
                            f"'{ir.OpTraits.__name__}'."
                        )
                    traits_defs.append(traits)
                    continue

                # Dunder fields are allowed (i.e. __orig_bases__, __annotations__, ...)
                # They are used by Python to store information about the class, so they
                # should not be considered as part of the operation definition.
                # Also, they can provide a possiblea escape hatch.
                if field_name[:2] == "__" and field_name[-2:] == "__":
                    continue

                # Methods, properties, and functions are allowed
                if isinstance(value, FunctionType | PropertyType | classmethod | staticmethod):
                    continue

                field_names.add(field_name)

                match value:
                    case ResultDef():
                        if type_var_mapping is not None:
                            value = replace(
                                value,
                                constr=value.constr.mapping_type_vars(type_var_mapping),
                            )
                        op_def.results.append((field_name, value))
                        continue
                    case OperandDef():
                        if type_var_mapping is not None:
                            value = replace(
                                value,
                                constr=value.constr.mapping_type_vars(type_var_mapping),
                            )
                        op_def.operands.append((field_name, value))
                        continue
                    case AttributeDef():
                        if type_var_mapping is not None:
                            value = replace(
                                value,
                                constr=value.constr.mapping_type_vars(type_var_mapping),
                            )
                        ir_name = field_name if value.ir_name is None else value.ir_name
                        op_def.attributes[ir_name] = value
                        op_def.accessor_names[field_name] = (ir_name, "attribute")
                        continue
                    case PropertyDef():
                        if type_var_mapping is not None:
                            value = replace(
                                value,
                                constr=value.constr.mapping_type_vars(type_var_mapping),
                            )
                        ir_name = field_name if value.ir_name is None else value.ir_name
                        op_def.properties[ir_name] = value
                        op_def.accessor_names[field_name] = (ir_name, "property")
                        continue
                    case RegionDef():
                        if type_var_mapping is not None:
                            value = replace(
                                value,
                                entry_args=value.entry_args.mapping_type_vars(type_var_mapping),
                            )
                        op_def.regions.append((field_name, value))
                        continue
                    case SuccessorDef():
                        op_def.successors.append((field_name, value))
                        continue
                    case _:
                        pass

                raise wrong_field_exception(field_name)

        if traits_defs:
            if len(traits_defs) == 1:
                op_def.traits = traits_defs[0]
            else:
                op_def.traits = ir.OpTraits(
                    lambda: tuple(trait for traits in traits_defs for trait in traits.gen_traits())
                )
        op_def.assembly_format = pyrdl_def.assembly_format
        op_def.custom_directives = {
            directive.__name__: directive for directive in pyrdl_def.custom_directives
        }
        if op_def.assembly_format is not None and any(_own_syntax(pyrdl_def)):
            raise PyRDLOpDefinitionError(
                "Cannot define both an assembly format (with the assembly_format "
                "variable) and the print and parse methods."
            )

        return op_def

    def verify(self, op: ir.Operation):
        """Given an IRDL definition, verify that an operation satisfies its invariants."""

        # Mapping from type variables to their concrete types.
        constraint_context = VerificationContext()

        # Verify operands.
        irdl_op_verify_arg_list(op, self, VarIRConstruct.OPERAND, constraint_context)

        # Verify results.
        irdl_op_verify_arg_list(op, self, VarIRConstruct.RESULT, constraint_context)

        # Verify regions.
        irdl_op_verify_regions(op, self, constraint_context)

        # Verify successors.
        verify_variadic_size(op, self, VarIRConstruct.SUCCESSOR)

        # Verify properties.
        for prop_name, attr_def in self.properties.items():
            if prop_name not in op.properties:
                if isinstance(attr_def, OptPropertyDef):
                    continue
                raise VerifyException(f"property '{prop_name}' expected in operation '{op.name}'")
            attr_def.constr.verify(op.properties[prop_name], constraint_context)

        for prop_name in op.properties.keys():
            if prop_name not in self.properties:
                raise VerifyException(
                    f"property '{prop_name}' is not defined by the operation '{op.name}'. "
                    "Use the dictionary attribute to add arbitrary information "
                    "to the operation."
                )

        # Verify attributes.
        for attr_name, attr_def in self.attributes.items():
            if attr_name not in op.attributes:
                if isinstance(attr_def, OptAttributeDef):
                    continue
                raise VerifyException(f"attribute '{attr_name}' expected in operation '{op.name}'")
            attr_def.constr.verify(op.attributes[attr_name], constraint_context)

        # Verify traits.
        for trait in self.traits:
            trait.verify(op)


class VarIRConstruct(Enum):
    """
    An enum representing the part of an IR that may be variadic.
    This contains operands, results, and regions.
    """

    OPERAND = 1
    RESULT = 2
    REGION = 3
    SUCCESSOR = 4


def get_construct_name(construct: VarIRConstruct) -> str:
    """Get the type name, this is used mostly for error messages."""
    match construct:
        case VarIRConstruct.OPERAND:
            return "operand"
        case VarIRConstruct.RESULT:
            return "result"
        case VarIRConstruct.REGION:
            return "region"
        case VarIRConstruct.SUCCESSOR:
            return "successor"


def get_plural_name(number: int, name: str) -> str:
    """
    Print a number followed by a name, possibly making the name plural.
    """
    return f"{number} {name}{'' if number == 1 else 's'}"


def get_construct_defs(
    op_def: OpDef, construct: VarIRConstruct
) -> (
    list[tuple[str, OperandDef]]
    | list[tuple[str, ResultDef]]
    | list[tuple[str, RegionDef]]
    | list[tuple[str, SuccessorDef]]
):
    """Get the definitions of this type in an operation definition."""
    match construct:
        case VarIRConstruct.OPERAND:
            return op_def.operands
        case VarIRConstruct.RESULT:
            return op_def.results
        case VarIRConstruct.REGION:
            return op_def.regions
        case VarIRConstruct.SUCCESSOR:
            return op_def.successors
    assert_never(construct)


def get_op_constructs(
    op: ir.Operation, construct: VarIRConstruct
) -> Sequence[ir.SSAValue] | Sequence[ir.OpResult] | Sequence[ir.Region] | Sequence[Successor]:
    """
    Get the list of arguments of the type in an operation.
    For example, if the argument type is an operand, get the list of
    operands.
    """
    match construct:
        case VarIRConstruct.OPERAND:
            return op.operands
        case VarIRConstruct.RESULT:
            return op.results
        case VarIRConstruct.REGION:
            return op.regions
        case VarIRConstruct.SUCCESSOR:
            return op.successors
    assert_never(construct)


def get_attr_size_option(
    construct: VarIRConstruct,
) -> type[AttrSizedSegments]:
    """Get the AttrSized option for this type."""
    match construct:
        case VarIRConstruct.OPERAND:
            return AttrSizedOperandSegments
        case VarIRConstruct.RESULT:
            return AttrSizedResultSegments
        case VarIRConstruct.REGION:
            return AttrSizedRegionSegments
        case VarIRConstruct.SUCCESSOR:
            return AttrSizedSuccessorSegments
    assert_never(construct)


def get_same_variadic_size_option(
    construct: VarIRConstruct,
) -> type[
    SameVariadicOperandSize
    | SameVariadicResultSize
    | SameVariadicRegionSize
    | SameVariadicSuccessorSize
]:
    """Get the AttrSized option for this type."""
    match construct:
        case VarIRConstruct.OPERAND:
            return SameVariadicOperandSize
        case VarIRConstruct.RESULT:
            return SameVariadicResultSize
        case VarIRConstruct.REGION:
            return SameVariadicRegionSize
        case VarIRConstruct.SUCCESSOR:
            return SameVariadicSuccessorSize
    assert_never(construct)


def get_multiple_variadic_options(
    construct: VarIRConstruct,
) -> list[type[IRDLOption]]:
    return [get_same_variadic_size_option(construct), get_attr_size_option(construct)]


def verify_variadic_attr_size(
    op: ir.Operation,
    op_def: OpDef,
    construct: VarIRConstruct,
    option: AttrSizedSegments,
):
    """
    Verify the number of 'construct' is valid, obtaining sizes from an attribute.
    """
    # Circular import because DenseArrayBase is defined using IRDL
    from forklift.dialects.builtin import DenseArrayBase, i32

    container = option.container(op)
    container_name = "property" if option.as_property else "attribute"

    # Check that the attribute is present
    if option.attribute_name not in container:
        raise VerifyException(
            f"Expected {option.attribute_name} {container_name} in {op.name} operation."
        )
    attribute = container[option.attribute_name]
    if not isinstance(attribute, DenseArrayBase) or attribute.elt_type != i32:  # pyright: ignore[reportUnknownMemberType]
        raise VerifyException(
            f"{option.attribute_name} {container_name} is expected to be a DenseArrayBase of i32."
        )

    defs = get_construct_defs(op_def, construct)
    def_sizes = attribute.get_values()

    if len(def_sizes) != len(defs):
        raise VerifyException(
            f"expected {len(defs)} values in {option.attribute_name}, but got {len(def_sizes)}"
        )

    segment_size = 0
    for l, (name, d) in zip(def_sizes, defs, strict=True):
        if l < 0:
            raise VerifyException(
                f"'{option.attribute_name}' attribute cannot have negative elements"
            )
        if isinstance(d, OptionalDef) and l not in (0, 1):
            raise VerifyException(f"expected 0 or 1 values for {name}, but got {l}")
        if not isinstance(d, VariadicDef) and l != 1:
            raise VerifyException(f"expected 1 value for {name}, but got {l}")
        segment_size += l

    constructs = get_op_constructs(op, construct)
    construct_count = len(constructs)
    if segment_size != construct_count:
        raise VerifyException(
            f"{get_construct_name(construct)} count ({construct_count}) does not match "
            f"with the total size ({segment_size}) specified in attribute "
            f"'{option.attribute_name}'"
        )


def verify_variadic_same_size(
    length: int, op_def: OpDef, construct: VarIRConstruct, construct_name: str
):
    """
    Verify the number of 'construct' is valid, assuming all variadics have the same size.
    """
    defs = get_construct_defs(op_def, construct)
    variadic_defs = tuple(d for _, d in defs if isinstance(d, VariadicDef))
    has_optional = any(isinstance(d, OptionalDef) for d in variadic_defs)

    # If there are no variadics arguments,
    # we just check that we have the right number of arguments
    if not variadic_defs:
        if length != len(defs):
            raise VerifyException(
                f"Expected {get_plural_name(len(defs), construct_name)}, but got {length}"
            )

    # If there is an optional argument they must all be empty or all be singletons
    elif has_optional:
        if length not in (len(defs), len(defs) - len(variadic_defs)):
            raise VerifyException(
                f"Expected {len(defs) - len(variadic_defs)} or {len(defs)} {construct_name}s, but got {length}"
            )

    # Otherwise they must all have the same size.
    else:
        # There must be enough arguments
        if length < len(defs) - len(variadic_defs):
            raise VerifyException(
                f"Expected at least {get_plural_name(len(defs) - len(variadic_defs), construct_name)}, "
                f"but got {length}"
            )
        # And the (variadic) arguments must be able to be split evenly between the definitions.
        if (length - len(defs)) % len(variadic_defs):
            raise VerifyException(
                f"Operation has {get_plural_name(length - len(defs) + len(variadic_defs), construct_name)} "
                f"for {len(variadic_defs)} variadic {get_construct_name(construct)}s marked as having the same size."
            )


def verify_variadic_size(op: ir.Operation, op_def: OpDef, construct: VarIRConstruct):
    """
    Verify the number of 'construct' is valid, given the number and type of variadic definitions.
    """
    attribute_option = get_attr_size_option(construct)

    # If the size is in the attributes, fetch it
    option = next((o for o in op_def.options if isinstance(o, attribute_option)), None)
    if option is not None:
        verify_variadic_attr_size(op, op_def, construct, option)
    else:
        verify_variadic_same_size(
            len(get_op_constructs(op, construct)),
            op_def,
            construct,
            get_construct_name(construct),
        )


def irdl_op_verify_regions(
    op: ir.Operation, op_def: OpDef, constraint_context: VerificationContext
):
    verify_variadic_size(op, op_def, VarIRConstruct.REGION)

    idx = 0
    for region_def_name, region_def in op_def.regions:
        regions: ir.Region | tuple[ir.Region, ...] | None = getattr(op, region_def_name)
        block_counts: list[int] = []
        entry_arg_types_list: list[Sequence[ir.Attribute] | None] = []
        if isinstance(regions, tuple):
            for region in regions:
                block_counts.append(len(region.blocks))
                entry_block = region.first_block
                entry_arg_types_list.append(entry_block and entry_block.arg_types)
        elif isinstance(regions, ir.Region):
            block_counts.append(len(regions.blocks))
            entry_block = regions.first_block
            entry_arg_types_list.append(entry_block and entry_block.arg_types)

        if isinstance(
            region_def,
            SingleBlockRegionDef | VarSingleBlockRegionDef | OptSingleBlockRegionDef,
        ):
            for i, block_count in enumerate(block_counts):
                if block_count != 1:
                    idx_msg = f"[{i}]" if isinstance(regions, tuple) else ""
                    raise VerifyException(
                        f"Region '{region_def_name}{idx_msg}' at position {idx + i} expected a single block, but got "
                        f"{block_count} blocks"
                    )
        for i, entry_arg_types in enumerate(entry_arg_types_list):
            if entry_arg_types is not None:
                try:
                    region_def.entry_args.verify(entry_arg_types, constraint_context)
                except VerifyException as e:
                    idx_msg = f"[{i}]" if isinstance(regions, tuple) else ""
                    raise VerifyException(
                        f"Region '{region_def_name}{idx_msg}' at position {idx + i} entry arguments do not verify:\n{e}"
                    ) from e
        idx += len(block_counts)


def irdl_op_verify_arg_list(
    op: ir.Operation,
    op_def: OpDef,
    construct: Literal[VarIRConstruct.OPERAND, VarIRConstruct.RESULT],
    constraint_context: VerificationContext,
) -> None:
    """Verify the argument list of an operation."""
    verify_variadic_size(op, op_def, construct)
    defs = op_def.operands if construct == VarIRConstruct.OPERAND else op_def.results

    idx = 0

    for arg_name, arg_def in defs:
        args: ir.SSAValue | ir.SSAValues | None = getattr(op, arg_name)
        if args is None:
            arg_types = ()
        elif not isinstance(args, Sequence):
            arg_types = (args.type,)
        else:
            arg_types = args.types
        length = len(arg_types)
        try:
            arg_def.constr.verify(arg_types, constraint_context)
        except VerifyException as e:
            if length == 0:
                pos = f"expected at position {idx}"
            elif length == 1:
                pos = f"at position {idx}"
            else:
                pos = f"at positions {idx} to {idx + length - 1}"
            raise VerifyException(
                f"{get_construct_name(construct)} '{arg_name}' {pos} does not verify:\n{e}"
            ) from e
        idx += length


@overload
def irdl_build_arg_list(
    construct: Literal[VarIRConstruct.OPERAND],
    args: Sequence[ir.SSAValue | Sequence[ir.SSAValue] | None],
    arg_defs: Sequence[tuple[str, OperandDef]],
    error_prefix: str,
) -> tuple[list[ir.SSAValue], list[int]]: ...


@overload
def irdl_build_arg_list(
    construct: Literal[VarIRConstruct.RESULT],
    args: Sequence[ir.Attribute | Sequence[ir.Attribute] | None],
    arg_defs: Sequence[tuple[str, ResultDef]],
    error_prefix: str,
) -> tuple[list[ir.Attribute], list[int]]: ...


@overload
def irdl_build_arg_list(
    construct: Literal[VarIRConstruct.REGION],
    args: Sequence[ir.Region | Sequence[ir.Region] | None],
    arg_defs: Sequence[tuple[str, RegionDef]],
    error_prefix: str,
) -> tuple[list[ir.Region], list[int]]: ...


@overload
def irdl_build_arg_list(
    construct: Literal[VarIRConstruct.SUCCESSOR],
    args: Sequence[Successor | Sequence[Successor] | None],
    arg_defs: Sequence[tuple[str, SuccessorDef]],
    error_prefix: str,
) -> tuple[list[Successor], list[int]]: ...


_T = TypeVar("_T")


def irdl_build_arg_list(
    construct: VarIRConstruct,
    args: Sequence[_T | Sequence[_T] | None],
    arg_defs: Sequence[tuple[str, Any]],
    error_prefix: str = "",
) -> tuple[list[_T], list[int]]:
    """Build a list of arguments (operands, results, regions)"""

    if len(args) != len(arg_defs):
        raise ValueError(
            f"Expected {len(arg_defs)} {get_construct_name(construct)}, but got {len(args)}"
        )

    res = list[_T]()
    arg_sizes = list[int]()

    for arg_idx, ((arg_name, arg_def), arg) in enumerate(zip(arg_defs, args)):
        if arg is None:
            if not isinstance(arg_def, OptionalDef):
                raise ValueError(
                    error_prefix
                    + f"passed None to a non-optional {construct} {arg_idx} '{arg_name}'"
                )
            arg_sizes.append(0)
        elif isinstance(arg, Sequence):
            arg = cast(Sequence[_T], arg)

            if not isinstance(arg_def, VariadicDef) and len(arg) != 1:
                raise ValueError(
                    error_prefix
                    + f"passed Sequence to non-variadic {construct} {arg_idx} '{arg_name}'"
                )

            # Check we have at most one argument for optional defintions.
            if isinstance(arg_def, OptionalDef) and len(arg) > 1:
                raise ValueError(
                    error_prefix + f"optional {construct} {arg_idx} '{arg_name}' "
                    "expects a list of size at most 1 or None, but "
                    f"got a list of size {len(arg)}"
                )

            res.extend(arg)
            arg_sizes.append(len(arg))
        else:
            res.append(arg)
            arg_sizes.append(1)
    return res, arg_sizes


def irdl_build_operations_arg(
    operand: ir.OperandArg | Sequence[ir.OperandArg] | None,
) -> ir.SSAValue | list[ir.SSAValue]:
    if operand is None:
        return []
    elif isinstance(operand, ir.SSAValue):
        return operand
    elif isinstance(operand, ir.Operation | ir.Use):
        return ir.SSAValue.get(operand)
    else:
        return [ir.SSAValue.get(op) for op in operand]


_RegionArg: TypeAlias = ir.Region | Sequence[ir.Operation] | Sequence[ir.Block]


def irdl_build_region_arg(r: _RegionArg) -> ir.Region:
    if isinstance(r, ir.Region):
        return r

    if not len(r):
        return ir.Region()

    if isinstance(r[0], ir.Operation):
        ops = cast(Sequence[ir.Operation], r)
        return ir.Region(ir.Block(ops))
    else:
        return ir.Region(cast(Sequence[ir.Block], r))


def irdl_build_regions_arg(
    r: _RegionArg | Sequence[_RegionArg] | None,
) -> ir.Region | list[ir.Region]:
    if r is None:
        return []
    elif isinstance(r, ir.Region):
        return r
    elif not len(r):
        return []
    elif isinstance(r[0], ir.Operation):
        ops = cast(Sequence[ir.Operation], r)
        return ir.Region(ir.Block(ops))
    elif isinstance(r[0], ir.Block):
        blocks = cast(Sequence[ir.Block], r)
        return ir.Region(blocks)
    else:
        return [irdl_build_region_arg(_r) for _r in cast(Sequence[_RegionArg], r)]


def irdl_op_init(
    self: IRDLOperation,
    op_def: OpDef,
    *,
    operands: Sequence[ir.OperandArg | Sequence[ir.OperandArg] | None],
    result_types: Sequence[ir.Attribute | Sequence[ir.Attribute] | None],
    properties: Mapping[str, ir.Attribute | None],
    attributes: Mapping[str, ir.Attribute | None],
    successors: Sequence[Successor | Sequence[Successor] | None],
    regions: Sequence[
        ir.Region
        | Sequence[ir.Operation]
        | Sequence[ir.Block]
        | Sequence[ir.Region | Sequence[ir.Operation] | Sequence[ir.Block]]
        | None
    ],
):
    """Builder for an irdl operation."""

    # We need irdl to define DenseArrayBase, but here we need
    # DenseArrayBase.
    # So we have a circular dependency that we solve by importing in this function.
    from forklift.dialects.builtin import DenseArrayBase, i32

    error_prefix = f"Error in {op_def.name} builder: "

    operands_arg = [irdl_build_operations_arg(operand) for operand in operands]

    regions_arg = [irdl_build_regions_arg(region) for region in regions]

    # Build the operands
    built_operands, operand_sizes = irdl_build_arg_list(
        VarIRConstruct.OPERAND, operands_arg, op_def.operands, error_prefix
    )

    # Build the results
    built_res_types, result_sizes = irdl_build_arg_list(
        VarIRConstruct.RESULT, result_types, op_def.results, error_prefix
    )

    # Build the regions
    built_regions, region_sizes = irdl_build_arg_list(
        VarIRConstruct.REGION, regions_arg, op_def.regions, error_prefix
    )

    # Build the successors
    built_successors, successor_sizes = irdl_build_arg_list(
        VarIRConstruct.SUCCESSOR, successors, op_def.successors, error_prefix
    )

    # Remove all None properties
    built_properties = dict[str, ir.Attribute]()
    for attr_name, attr in properties.items():
        if attr is None:
            continue
        built_properties[attr_name] = attr

    # Remove all None attributes
    built_attributes = dict[str, ir.Attribute]()
    for attr_name, attr in attributes.items():
        if attr is None:
            continue
        built_attributes[attr_name] = attr

    # Take care of variadic operand and result segment sizes.
    for option in op_def.options:
        match option:
            case AttrSizedSegments():
                container = built_properties if option.as_property else built_attributes
                match option:
                    case AttrSizedOperandSegments():
                        container[AttrSizedOperandSegments.attribute_name] = (
                            DenseArrayBase.from_list(i32, operand_sizes)
                        )

                    case AttrSizedResultSegments():
                        container[AttrSizedResultSegments.attribute_name] = (
                            DenseArrayBase.from_list(i32, result_sizes)
                        )

                    case AttrSizedRegionSegments():
                        container[AttrSizedRegionSegments.attribute_name] = (
                            DenseArrayBase.from_list(i32, region_sizes)
                        )

                    case AttrSizedSuccessorSegments():
                        container[AttrSizedSuccessorSegments.attribute_name] = (
                            DenseArrayBase.from_list(i32, successor_sizes)
                        )
                    case _:
                        raise ValueError(
                            f"Unexpected option {option} in operation definition {op_def}."
                        )
            case SameVariadicSize():
                match option:
                    case SameVariadicOperandSize():
                        sizes = operand_sizes
                        construct = VarIRConstruct.OPERAND
                    case SameVariadicResultSize():
                        sizes = result_sizes
                        construct = VarIRConstruct.RESULT
                    case SameVariadicRegionSize():
                        sizes = region_sizes
                        construct = VarIRConstruct.REGION
                    case SameVariadicSuccessorSize():
                        sizes = successor_sizes
                        construct = VarIRConstruct.SUCCESSOR
                    case _:
                        raise ValueError(
                            f"Unexpected option {option} in operation definition {op_def}."
                        )
                variadic_sizes = [
                    size
                    for (size, def_) in zip(sizes, get_construct_defs(op_def, construct))
                    if isinstance(def_[1], VariadicDef)
                ]
                if any(size != variadic_sizes[0] for size in variadic_sizes[1:]):
                    raise ValueError(
                        f"Variadic {get_construct_name(construct)}s have different sizes: {variadic_sizes}"
                    )
            case _:
                pass

    ir.Operation.__init__(
        self,
        operands=built_operands,
        result_types=built_res_types,
        properties=built_properties,
        attributes=built_attributes,
        successors=built_successors,
        regions=built_regions,
    )


def _places(op_def: OpDef, construct: VarIRConstruct) -> _native.Places:
    """Tell Rust how many operands, say, belong to each name that a class has for them."""
    counts = [
        "optional"
        if isinstance(d, OptionalDef)
        else "many"
        if isinstance(d, VariadicDef)
        else "one"
        for _, d in get_construct_defs(op_def, construct)
    ]
    segments = get_attr_size_option(construct)
    options = [option for option in op_def.options if isinstance(option, segments)]
    sizes = (options[0].attribute_name, options[0].as_property) if options else None
    return _native.Places(get_construct_name(construct), counts, sizes)


def irdl_op_arg_definition(
    new_attrs: dict[str, Any], construct: VarIRConstruct, op_def: OpDef
) -> None:
    defs = get_construct_defs(op_def, construct)
    variadics_option = get_multiple_variadic_options(construct)
    has_option = any(isinstance(o, tuple(variadics_option)) for o in op_def.options)
    if sum(isinstance(d, VariadicDef) for _, d in defs) > 1 and not has_option:
        names = list(option.__name__ for option in variadics_option)
        names, last_name = names[:-1], names[-1]
        raise PyRDLOpDefinitionError(
            f"Operation {op_def.name} defines more than two variadic "
            f"{get_construct_name(construct)}s, but do not define any of "
            f"{', '.join(names)} or {last_name} PyRDL options."
        )
    places = _places(op_def, construct)
    for arg_idx, (arg_name, _) in enumerate(defs):
        new_attrs[arg_name] = _native.PartField(places, arg_idx)


def get_accessors_from_op_def(op_def: OpDef, custom_verify: Any | None) -> dict[str, Any]:
    """Get python accessors from an operation definition."""
    new_attrs = dict[str, Any]()

    # Add operand access fields
    irdl_op_arg_definition(new_attrs, VarIRConstruct.OPERAND, op_def)

    # Add result access fields
    irdl_op_arg_definition(new_attrs, VarIRConstruct.RESULT, op_def)

    # Add region access fields
    irdl_op_arg_definition(new_attrs, VarIRConstruct.REGION, op_def)

    # Add successor access fields
    irdl_op_arg_definition(new_attrs, VarIRConstruct.SUCCESSOR, op_def)

    for accessor_name, (attribute_name, attribute_type) in op_def.accessor_names.items():
        is_property = attribute_type == "property"
        attr_def = (op_def.properties if is_property else op_def.attributes)[attribute_name]
        new_attrs[accessor_name] = _native.AttributeField(
            attribute_name,
            is_property=is_property,
            is_optional=isinstance(attr_def, OptionalDef),
            default=attr_def.default_value,
        )

    # If the traits are already defined then this is a no-op, as the new attrs are
    # passed after the existing attrs, otherwise this sets an empty OpTraits.
    new_attrs["traits"] = op_def.traits

    @classmethod
    def get_irdl_definition(cls: type[IRDLOperationInvT]):
        return op_def

    new_attrs["get_irdl_definition"] = get_irdl_definition

    if op_def.assembly_format is not None:
        from forklift.irdl.declarative_assembly_format import FormatProgram

        try:
            assembly_program = FormatProgram.from_str(op_def.assembly_format, op_def)
        except ParseError as e:
            raise PyRDLOpDefinitionError(f"Error in the assembly format:\n{e}") from e

        @classmethod
        def parse_with_format(cls: type[IRDLOperationInvT], parser: Parser) -> IRDLOperationInvT:
            return assembly_program.parse(parser, cls)

        def print_with_format(self: IRDLOperation, printer: Printer) -> None:
            assembly_program.print(printer, self)

        new_attrs["parse"] = parse_with_format
        new_attrs["print"] = print_with_format

    if custom_verify is not None:

        def verify_(self: IRDLOperation):
            op_def.verify(self)
            custom_verify(self)

        new_attrs["verify_"] = verify_
    else:

        def verify_(self: IRDLOperation):
            op_def.verify(self)

        new_attrs["verify_"] = verify_

    return new_attrs


def irdl_op_definition(cls: type[IRDLOperationInvT]) -> type[IRDLOperationInvT]:
    """Decorator used on classes to define a new operation definition."""

    assert issubclass(cls, IRDLOperation), (
        f"class {cls.__name__} should be a subclass of IRDLOperation"
    )

    op_def = OpDef.from_pyrdl(cls)
    if cls.__module__.startswith("forklift.dialects."):
        kind = _native.rust_kind(cls, cls.name, False)
        if kind is not None:
            # Rust declares it, and then reads, writes and checks its operations.
            cls._kind_number = kind
            op_def.assembly_format = None
    new_attrs = get_accessors_from_op_def(op_def, getattr(cls, "verify_", None))

    for k, v in new_attrs.items():
        setattr(cls, k, v)

    return cls
