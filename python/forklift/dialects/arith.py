# Ported from xDSL (849fa62), xdsl/dialects/arith.py. See NOTICE.

"""The `arith` dialect: arithmetic on integers, floats, and vectors and tensors of them.

Rust reads, writes and checks these operations. So what a class says about an operand or a result
gives the type of the field, and isn't checked again.
"""

from __future__ import annotations

import abc
from collections.abc import Iterable, Mapping
from typing import ClassVar, Literal, cast

from forklift.dialect_interfaces.constant_materialization import (
    ConstantMaterializationInterface,
)
from forklift.dialects.builtin import (
    AnyFloat,
    AnySignlessIntegerType,
    DenseIntOrFPElementsAttr,
    DenseResourceAttr,
    FloatAttr,
    IndexType,
    IntAttr,
    IntegerAttr,
    IntegerType,
    MemRefType,
    TensorType,
    UnitAttr,
    UnrankedTensorType,
    VectorType,
    container_of,
)
from forklift.dialects.utils import BitEnumAttribute, FastMathAttrBase, FastMathFlag
from forklift.ir import (
    Attribute,
    Dialect,
    OperandArg,
    Operation,
    SSAValue,
)
from forklift.irdl import (
    AnyAttr,
    AnyOf,
    IRDLOperation,
    ParamAttrConstraint,
    VarConstraint,
    irdl_attr_definition,
    irdl_op_definition,
    operand_def,
    opt_prop_def,
    prop_def,
    result_def,
    traits_def,
)
from forklift.traits import (
    Commutative,
    ConstantLike,
    NoMemoryEffect,
    Pure,
    SameOperandsAndResultType,
)
from forklift.utils.exceptions import VerifyException
from forklift.utils.str_enum import StrEnum

boolLike = container_of(IntegerType(1))
signlessIntegerLike = container_of(AnyOf.get(IntegerType, IndexType))
floatingPointLike = container_of(AnyFloat)
fixedWidthIntegerLike = container_of(IntegerType)


CMPI_COMPARISON_OPERATIONS = [
    "eq",
    "ne",
    "slt",
    "sle",
    "sgt",
    "sge",
    "ult",
    "ule",
    "ugt",
    "uge",
]

CMPF_COMPARISON_OPERATIONS = [
    "false",
    "oeq",
    "ogt",
    "oge",
    "olt",
    "ole",
    "one",
    "ord",
    "ueq",
    "ugt",
    "uge",
    "ult",
    "ule",
    "une",
    "uno",
    "true",
]


@irdl_attr_definition
class FastMathFlagsAttr(FastMathAttrBase):
    """
    arith.fastmath is a mirror of LLVMs fastmath flags.
    """

    name = "arith.fastmath"

    def __init__(self, flags: Iterable[FastMathFlag] | Literal["none", "fast"] | None):
        # irdl_attr_definition defines an __init__ if none is defined, so we need to
        # explicitely define one here.
        super().__init__(flags)


class IntegerOverflowFlag(StrEnum):
    NSW = "nsw"
    NUW = "nuw"


@irdl_attr_definition
class IntegerOverflowAttr(BitEnumAttribute[IntegerOverflowFlag]):
    name = "arith.overflow"

    none_value = "none"

    def __init__(self, flags: Iterable[IntegerOverflowFlag] | Literal["none"] | None):
        # irdl_attr_definition defines an __init__ if none is defined, so we need to
        # explicitely define one here.
        super().__init__(flags)


@irdl_op_definition
class ConstantOp(IRDLOperation):
    name = "arith.constant"
    _T: ClassVar = VarConstraint("T", AnyAttr())
    result = result_def(_T)
    value = prop_def(
        ParamAttrConstraint.get(IntegerAttr, None, _T & (AnySignlessIntegerType | IndexType))
        | ParamAttrConstraint.get(FloatAttr, None, _T)
        | ParamAttrConstraint.get(DenseIntOrFPElementsAttr, _T, None)
        | ParamAttrConstraint.get(DenseResourceAttr, None, _T)
    )

    traits = traits_def(Pure(), ConstantLike())

    def __init__(
        self,
        value: IntegerAttr | FloatAttr | DenseIntOrFPElementsAttr | DenseResourceAttr,
        value_type: Attribute | None = None,
    ):
        if value_type is None:
            value_type = value.get_type()

        super().__init__(operands=[], result_types=[value_type], properties={"value": value})

    @staticmethod
    def from_int_and_width(
        value: int | IntAttr,
        value_type: int | IntegerType | IndexType,
        *,
        truncate_bits: bool = False,
    ) -> ConstantOp:
        if isinstance(value_type, int):
            value_type = IntegerType(value_type)
        return ConstantOp.create(
            result_types=[value_type],
            properties={"value": IntegerAttr(value, value_type, truncate_bits=truncate_bits)},
        )


class SignlessIntegerBinaryOperation(IRDLOperation, abc.ABC):
    """A generic base class for arith's binary operations on signless integers."""

    T: ClassVar = VarConstraint("T", signlessIntegerLike)

    lhs = operand_def(T)
    rhs = operand_def(T)
    result = result_def(T)

    traits = traits_def(SameOperandsAndResultType())

    assembly_format = "$lhs `,` $rhs attr-dict `:` type($result)"

    def __init__(
        self,
        operand1: OperandArg,
        operand2: OperandArg,
        result_type: Attribute | None = None,
    ):
        if result_type is None:
            result_type = SSAValue.get(operand1).type
        super().__init__(operands=[operand1, operand2], result_types=[result_type])

    def __hash__(self) -> int:
        return id(self)


class SignlessIntegerBinaryOperationWithOverflow(SignlessIntegerBinaryOperation, abc.ABC):
    """
    A generic base class for arith's binary operations on signless integers which
    can overflow.
    """

    overflow_flags = prop_def(
        IntegerOverflowAttr,
        default_value=IntegerOverflowAttr("none"),
        prop_name="overflowFlags",
    )

    assembly_format = "$lhs `,` $rhs (`overflow` `` $overflowFlags^)? attr-dict `:` type($result)"

    def __init__(
        self,
        operand1: OperandArg,
        operand2: OperandArg,
        result_type: Attribute | None = None,
        overflow: IntegerOverflowAttr = IntegerOverflowAttr("none"),
    ):
        if result_type is None:
            result_type = SSAValue.get(operand1).type
        IRDLOperation.__init__(
            self,
            operands=[operand1, operand2],
            properties={"overflowFlags": overflow},
            result_types=[result_type],
        )


class FloatingPointLikeBinaryOperation(IRDLOperation, abc.ABC):
    """A generic base class for arith's binary operations on floats."""

    T: ClassVar = VarConstraint("T", floatingPointLike)

    lhs = operand_def(T)
    rhs = operand_def(T)
    result = result_def(T)

    fastmath = prop_def(FastMathFlagsAttr, default_value=FastMathFlagsAttr("none"))

    traits = traits_def(SameOperandsAndResultType())

    def __init__(
        self,
        operand1: OperandArg,
        operand2: OperandArg,
        flags: FastMathFlagsAttr | None = None,
        result_type: Attribute | None = None,
    ):
        if result_type is None:
            result_type = SSAValue.get(operand1).type
        super().__init__(
            operands=[operand1, operand2],
            result_types=[result_type],
            properties={"fastmath": flags},
        )

    assembly_format = "$lhs `,` $rhs (`fastmath` `` $fastmath^)? attr-dict `:` type($result)"


@irdl_op_definition
class AddiOp(SignlessIntegerBinaryOperationWithOverflow):
    name = "arith.addi"

    traits = traits_def(Pure(), Commutative())


@irdl_op_definition
class AddUIExtendedOp(IRDLOperation):
    """
    An add operation on an unsigned representation of integers that returns a flag
    indicating if the result overflowed.
    """

    name = "arith.addui_extended"

    T: ClassVar = VarConstraint("T", signlessIntegerLike)

    lhs = operand_def(T)
    rhs = operand_def(T)

    sum = result_def(T)
    overflow = result_def(boolLike)

    traits = traits_def(Pure(), Commutative())

    def __init__(
        self,
        operand1: OperandArg,
        operand2: OperandArg,
        attributes: Mapping[str, Attribute] | None = None,
        result_type: Attribute | None = None,
    ):
        if result_type is None:
            result_type = SSAValue.get(operand1).type
        overflow_type = AddUIExtendedOp.infer_overflow_type(result_type)
        super().__init__(
            operands=[operand1, operand2],
            result_types=[result_type, overflow_type],
            attributes=attributes,
        )

    @staticmethod
    def infer_overflow_type(input_type: Attribute) -> Attribute:
        if isinstance(input_type, IntegerType | IndexType):
            return IntegerType(1)
        if isinstance(input_type, VectorType):
            return VectorType(IntegerType(1), input_type.shape, input_type.scalable_dims)
        if isinstance(input_type, UnrankedTensorType):
            return UnrankedTensorType(IntegerType(1))
        if isinstance(input_type, TensorType):
            return TensorType(IntegerType(1), input_type.shape, input_type.encoding)
        raise ValueError(f"Unsupported input type for {AddUIExtendedOp.name}: {input_type}")


@irdl_op_definition
class MuliOp(SignlessIntegerBinaryOperationWithOverflow):
    name = "arith.muli"

    traits = traits_def(Pure(), Commutative())


class MulExtendedBase(IRDLOperation):
    """Base class for extended multiplication operations."""

    T: ClassVar = VarConstraint("T", signlessIntegerLike)

    lhs = operand_def(T)
    rhs = operand_def(T)
    low = result_def(T)
    high = result_def(T)

    traits = traits_def(Pure(), Commutative())

    def __init__(
        self,
        operand1: SSAValue,
        operand2: SSAValue,
        result_type: Attribute | None = None,
    ):
        if result_type is None:
            result_type = SSAValue.get(operand1).type
        super().__init__(operands=[operand1, operand2], result_types=[result_type, result_type])

    assembly_format = "$lhs `,` $rhs attr-dict `:` type($lhs)"


@irdl_op_definition
class MulUIExtendedOp(MulExtendedBase):
    """Extended unsigned integer multiplication operation."""

    name = "arith.mului_extended"


@irdl_op_definition
class MulSIExtendedOp(MulExtendedBase):
    """Extended unsigned integer multiplication operation."""

    name = "arith.mulsi_extended"


@irdl_op_definition
class SubiOp(SignlessIntegerBinaryOperationWithOverflow):
    name = "arith.subi"

    traits = traits_def(Pure())


@irdl_op_definition
class DivUIOp(SignlessIntegerBinaryOperation):
    """
    Unsigned integer division. Rounds towards zero. Treats the leading bit as
    the most significant, i.e. for `i16` given two's complement representation,
    `6 / -2 = 6 / (2^16 - 2) = 0`.
    """

    name = "arith.divui"

    is_exact = opt_prop_def(UnitAttr, prop_name="isExact")

    traits = traits_def(NoMemoryEffect())


@irdl_op_definition
class DivSIOp(SignlessIntegerBinaryOperation):
    """
    Signed integer division. Rounds towards zero. Treats the leading bit as
    sign, i.e. `6 / -2 = -3`.
    """

    name = "arith.divsi"

    is_exact = opt_prop_def(UnitAttr, prop_name="isExact")

    traits = traits_def(NoMemoryEffect())


@irdl_op_definition
class FloorDivSIOp(SignlessIntegerBinaryOperation):
    """
    Signed floor integer division. Rounds towards negative infinity i.e. `5 / -2 = -3`.
    """

    name = "arith.floordivsi"

    traits = traits_def(Pure())


@irdl_op_definition
class CeilDivSIOp(SignlessIntegerBinaryOperation):
    name = "arith.ceildivsi"

    traits = traits_def(NoMemoryEffect())


@irdl_op_definition
class CeilDivUIOp(SignlessIntegerBinaryOperation):
    name = "arith.ceildivui"

    traits = traits_def(NoMemoryEffect())


@irdl_op_definition
class RemUIOp(SignlessIntegerBinaryOperation):
    name = "arith.remui"

    traits = traits_def(NoMemoryEffect())


@irdl_op_definition
class RemSIOp(SignlessIntegerBinaryOperation):
    name = "arith.remsi"

    traits = traits_def(NoMemoryEffect())


@irdl_op_definition
class MinUIOp(SignlessIntegerBinaryOperation):
    name = "arith.minui"

    traits = traits_def(Pure(), Commutative())


@irdl_op_definition
class MaxUIOp(SignlessIntegerBinaryOperation):
    name = "arith.maxui"

    traits = traits_def(Pure(), Commutative())


@irdl_op_definition
class MinSIOp(SignlessIntegerBinaryOperation):
    name = "arith.minsi"

    traits = traits_def(Pure(), Commutative())


@irdl_op_definition
class MaxSIOp(SignlessIntegerBinaryOperation):
    name = "arith.maxsi"

    traits = traits_def(Pure(), Commutative())


@irdl_op_definition
class AndIOp(SignlessIntegerBinaryOperation):
    name = "arith.andi"

    traits = traits_def(Pure(), Commutative())


@irdl_op_definition
class OrIOp(SignlessIntegerBinaryOperation):
    name = "arith.ori"

    traits = traits_def(Pure(), Commutative())


@irdl_op_definition
class XOrIOp(SignlessIntegerBinaryOperation):
    name = "arith.xori"

    traits = traits_def(Pure(), Commutative())


@irdl_op_definition
class ShLIOp(SignlessIntegerBinaryOperationWithOverflow):
    """
    The `shli` operation shifts an integer value to the left by a variable
    amount. The low order bits are filled with zeros.
    """

    name = "arith.shli"

    traits = traits_def(Pure())


@irdl_op_definition
class ShRUIOp(SignlessIntegerBinaryOperation):
    """
    The `shrui` operation shifts an integer value to the right by a variable
    amount. The integer is interpreted as unsigned. The high order bits are
    always filled with zeros.
    """

    name = "arith.shrui"

    is_exact = opt_prop_def(UnitAttr, prop_name="isExact")

    traits = traits_def(Pure())


@irdl_op_definition
class ShRSIOp(SignlessIntegerBinaryOperation):
    """
    The `shrsi` operation shifts an integer value to the right by a variable
    amount. The integer is interpreted as signed. The high order bits in the
    output are filled with copies of the most-significant bit of the shifted
    value (which means that the sign of the value is preserved).
    """

    name = "arith.shrsi"

    is_exact = opt_prop_def(UnitAttr, prop_name="isExact")

    traits = traits_def(Pure())


class ComparisonOperation(IRDLOperation):
    """
    A generic comparison operation, operation definitions inherit this class.

    The first argument to these comparison operations is the type of comparison
    being performed, the following comparisons are supported:

    -   equal (mnemonic: `"eq"`; integer value: `0`)
    -   not equal (mnemonic: `"ne"`; integer value: `1`)
    -   signed less than (mnemonic: `"slt"`; integer value: `2`)
    -   signed less than or equal (mnemonic: `"sle"`; integer value: `3`)
    -   signed greater than (mnemonic: `"sgt"`; integer value: `4`)
    -   signed greater than or equal (mnemonic: `"sge"`; integer value: `5`)
    -   unsigned less than (mnemonic: `"ult"`; integer value: `6`)
    -   unsigned less than or equal (mnemonic: `"ule"`; integer value: `7`)
    -   unsigned greater than (mnemonic: `"ugt"`; integer value: `8`)
    -   unsigned greater than or equal (mnemonic: `"uge"`; integer value: `9`)
    """

    @staticmethod
    def _get_comparison_predicate(mnemonic: str, comparison_operations: dict[str, int]) -> int:
        if mnemonic in comparison_operations:
            return comparison_operations[mnemonic]
        else:
            raise VerifyException(f"Unknown comparison mnemonic: {mnemonic}")

    @staticmethod
    def _validate_operand_types(operand1: SSAValue, operand2: SSAValue):
        if operand1.type != operand2.type:
            raise TypeError(
                f"Comparison operands must have same type, but "
                f"provided {operand1.type} and {operand2.type}"
            )

    @staticmethod
    def infer_result_type(operand_type: Attribute) -> Attribute:
        if isinstance(operand_type, VectorType):
            return VectorType(IntegerType(1), operand_type.shape, operand_type.scalable_dims)
        if isinstance(operand_type, TensorType):
            return TensorType(IntegerType(1), operand_type.shape, operand_type.encoding)
        return IntegerType(1)

    def verify_(self):
        operand_type = self.operands[0].type
        expected_result_type = self.infer_result_type(operand_type)
        if self.results[0].type != expected_result_type:
            raise VerifyException(
                f"result type {self.results[0].type} does not match operand type "
                f"{operand_type}. Expected {expected_result_type}"
            )

    traits = traits_def(Pure())


@irdl_op_definition
class CmpiOp(ComparisonOperation):
    """
    The cmpi operation is a generic comparison for integer-like types. Its two
    arguments can be integers, vectors or tensors thereof as long as their types
    match. The operation produces an i1 for the former case, a vector or a
    tensor of i1 with the same shape as inputs in the other cases.

    The result is `1` if the comparison is true and `0` otherwise. For vector or
    tensor operands, the comparison is performed elementwise and the element of
    the result indicates whether the comparison is true for the operand elements
    with the same indices as those of the result.

    Example:

    // Custom form of scalar "signed less than" comparison.
    %x = arith.cmpi slt, %lhs, %rhs : i32

    // Generic form of the same operation.
    %x = "arith.cmpi"(%lhs, %rhs) {predicate = 2 : i64} : (i32, i32) -> i1

    // Custom form of vector equality comparison.
    %x = arith.cmpi eq, %lhs, %rhs : vector<4xi64>

    // Generic form of the same operation.
    %x = "arith.cmpi"(%lhs, %rhs) {predicate = 0 : i64}
        : (vector<4xi64>, vector<4xi64>) -> vector<4xi1>
    """

    name = "arith.cmpi"
    T: ClassVar = VarConstraint("T", signlessIntegerLike)

    predicate = prop_def(IntegerAttr)
    lhs = operand_def(T)
    rhs = operand_def(T)
    result = result_def(boolLike)

    traits = traits_def(Pure())

    def __init__(
        self,
        operand1: OperandArg,
        operand2: OperandArg,
        arg: int | str,
    ):
        operand1 = SSAValue.get(operand1)
        operand2 = SSAValue.get(operand2)
        CmpiOp._validate_operand_types(operand1, operand2)

        if isinstance(arg, str):
            cmpi_comparison_operations = {
                "eq": 0,
                "ne": 1,
                "slt": 2,
                "sle": 3,
                "sgt": 4,
                "sge": 5,
                "ult": 6,
                "ule": 7,
                "ugt": 8,
                "uge": 9,
            }
            arg = CmpiOp._get_comparison_predicate(arg, cmpi_comparison_operations)

        super().__init__(
            operands=[operand1, operand2],
            result_types=[CmpiOp.infer_result_type(operand1.type)],
            properties={"predicate": IntegerAttr(arg, 64)},
        )


@irdl_op_definition
class CmpfOp(ComparisonOperation):
    """
    The cmpf operation compares its two operands according to the float
    comparison rules and the predicate specified by the respective attribute.
    The predicate defines the type of comparison: (un)orderedness, (in)equality
    and signed less/greater than (or equal to) as well as predicates that are
    always true or false.  The operands must have the same type, and this type
    must be a float type, or a vector or tensor thereof.  The result is an i1,
    or a vector/tensor thereof having the same shape as the inputs. Unlike cmpi,
    the operands are always treated as signed. The u prefix indicates
    *unordered* comparison, not unsigned comparison, so "une" means unordered or
    not equal. For the sake of readability by humans, custom assembly form for
    the operation uses a string-typed attribute for the predicate.  The value of
    this attribute corresponds to lower-cased name of the predicate constant,
    e.g., "one" means "ordered not equal".  The string representation of the
    attribute is merely a syntactic sugar and is converted to an integer
    attribute by the parser.

    Example:

    %r1 = arith.cmpf oeq, %0, %1 : f32
    %r2 = arith.cmpf ult, %0, %1 : tensor<42x42xf64>
    %r3 = "arith.cmpf"(%0, %1) {predicate: 0} : (f8, f8) -> i1
    """

    name = "arith.cmpf"
    T: ClassVar = VarConstraint("T", floatingPointLike)

    predicate = prop_def(IntegerAttr)
    lhs = operand_def(T)
    rhs = operand_def(T)
    fastmath = prop_def(FastMathFlagsAttr, default_value=FastMathFlagsAttr("none"))
    result = result_def(boolLike)

    traits = traits_def(Pure())

    def __init__(
        self,
        operand1: OperandArg,
        operand2: OperandArg,
        arg: int | str,
        fastmath: FastMathFlagsAttr = FastMathFlagsAttr("none"),
    ):
        operand1 = SSAValue.get(operand1)
        operand2 = SSAValue.get(operand2)

        CmpfOp._validate_operand_types(operand1, operand2)

        if isinstance(arg, str):
            cmpf_comparison_operations = {
                "false": 0,
                "oeq": 1,
                "ogt": 2,
                "oge": 3,
                "olt": 4,
                "ole": 5,
                "one": 6,
                "ord": 7,
                "ueq": 8,
                "ugt": 9,
                "uge": 10,
                "ult": 11,
                "ule": 12,
                "une": 13,
                "uno": 14,
                "true": 15,
            }
            arg = CmpfOp._get_comparison_predicate(arg, cmpf_comparison_operations)

        super().__init__(
            operands=[operand1, operand2],
            result_types=[CmpfOp.infer_result_type(operand1.type)],
            properties={
                "predicate": IntegerAttr(arg, 64),
                "fastmath": fastmath,
            },
        )


@irdl_op_definition
class SelectOp(IRDLOperation):
    """
    The `arith.select` operation chooses one value based on a binary condition
    supplied as its first operand. If the value of the first operand is `1`,
    the second operand is chosen, otherwise the third operand is chosen.
    The second and the third operand must have the same type.
    """

    name = "arith.select"

    _T: ClassVar = VarConstraint("_T", AnyAttr())
    cond = operand_def(boolLike)
    lhs = operand_def(_T)
    rhs = operand_def(_T)
    result = result_def(_T)

    traits = traits_def(Pure())

    def __init__(
        self,
        operand1: OperandArg,
        operand2: OperandArg,
        operand3: OperandArg,
    ):
        operand2 = SSAValue.get(operand2)
        super().__init__(operands=[operand1, operand2, operand3], result_types=[operand2.type])


@irdl_op_definition
class AddfOp(FloatingPointLikeBinaryOperation):
    name = "arith.addf"

    roundingmode = opt_prop_def(IntegerAttr)

    traits = traits_def(Pure(), Commutative())


@irdl_op_definition
class SubfOp(FloatingPointLikeBinaryOperation):
    name = "arith.subf"

    roundingmode = opt_prop_def(IntegerAttr)

    traits = traits_def(Pure())


@irdl_op_definition
class MulfOp(FloatingPointLikeBinaryOperation):
    name = "arith.mulf"

    roundingmode = opt_prop_def(IntegerAttr)

    traits = traits_def(Pure(), Commutative())


@irdl_op_definition
class DivfOp(FloatingPointLikeBinaryOperation):
    name = "arith.divf"

    roundingmode = opt_prop_def(IntegerAttr)

    traits = traits_def(Pure())


@irdl_op_definition
class NegfOp(IRDLOperation):
    name = "arith.negf"

    _T: ClassVar = VarConstraint("_T", floatingPointLike)

    fastmath = prop_def(FastMathFlagsAttr, default_value=FastMathFlagsAttr("none"))
    operand = operand_def(_T)
    result = result_def(_T)

    traits = traits_def(Pure(), SameOperandsAndResultType())

    def __init__(self, operand: OperandArg, fastmath: FastMathFlagsAttr | None = None):
        operand = SSAValue.get(operand)
        super().__init__(
            properties={"fastmath": fastmath},
            operands=[operand],
            result_types=[operand.type],
        )


@irdl_op_definition
class MaximumfOp(FloatingPointLikeBinaryOperation):
    """
    Returns the maximum of the two arguments, treating -0.0 as less than +0.0.
    If one of the arguments is NaN, then the result is also NaN.
    """

    name = "arith.maximumf"

    traits = traits_def(Pure(), Commutative())


@irdl_op_definition
class MaxnumfOp(FloatingPointLikeBinaryOperation):
    """
    Returns the maximum of the two arguments.
    If the arguments are -0.0 and +0.0, then the result is either of them.
    If one of the arguments is NaN, then the result is the other argument.
    """

    name = "arith.maxnumf"

    traits = traits_def(Pure(), Commutative())


@irdl_op_definition
class MinimumfOp(FloatingPointLikeBinaryOperation):
    """
    Returns the minimum of the two arguments, treating -0.0 as less than +0.0.
    If one of the arguments is NaN, then the result is also NaN.
    """

    name = "arith.minimumf"

    traits = traits_def(Pure(), Commutative())


@irdl_op_definition
class MinnumfOp(FloatingPointLikeBinaryOperation):
    """
    Returns the minimum of the two arguments. If the arguments are -0.0 and +0.0, then the result is either of them.
    If one of the arguments is NaN, then the result is the other argument.
    """

    name = "arith.minnumf"

    traits = traits_def(Pure(), Commutative())


@irdl_op_definition
class BitcastOp(IRDLOperation):
    name = "arith.bitcast"

    input = operand_def(
        container_of(IntegerType | IndexType | AnyFloat)
        | MemRefType.constr(element_type=AnyFloat | AnySignlessIntegerType)
    )
    result = result_def(
        container_of(IntegerType | IndexType | AnyFloat)
        | MemRefType.constr(element_type=AnyFloat | AnySignlessIntegerType)
    )

    traits = traits_def(Pure())

    def __init__(self, in_arg: OperandArg, target_type: Attribute):
        super().__init__(operands=[in_arg], result_types=[target_type])


@irdl_op_definition
class IndexCastOp(IRDLOperation):
    name = "arith.index_cast"

    input = operand_def(signlessIntegerLike)

    result = result_def(signlessIntegerLike)

    traits = traits_def(Pure())

    def __init__(self, input_arg: OperandArg, target_type: Attribute):
        super().__init__(operands=[input_arg], result_types=[target_type])


class FloatingPointToIntegerBaseOp(IRDLOperation, abc.ABC):
    input = operand_def(floatingPointLike)
    result = result_def(fixedWidthIntegerLike)

    assembly_format = "$input attr-dict `:` type($input) `to` type($result)"

    traits = traits_def(Pure())

    def __init__(self, op: OperandArg, target_type: Attribute):
        super().__init__(operands=[op], result_types=[target_type])


@irdl_op_definition
class FPToSIOp(FloatingPointToIntegerBaseOp):
    name = "arith.fptosi"


@irdl_op_definition
class FPToUIOp(FloatingPointToIntegerBaseOp):
    name = "arith.fptoui"


class IntegerToFloatingPointBaseOp(IRDLOperation, abc.ABC):
    input = operand_def(fixedWidthIntegerLike)
    result = result_def(floatingPointLike)

    assembly_format = "$input attr-dict `:` type($input) `to` type($result)"

    traits = traits_def(Pure())

    def __init__(self, op: OperandArg, target_type: Attribute):
        super().__init__(operands=[op], result_types=[target_type])


@irdl_op_definition
class SIToFPOp(IntegerToFloatingPointBaseOp):
    name = "arith.sitofp"


@irdl_op_definition
class UIToFPOp(IntegerToFloatingPointBaseOp):
    name = "arith.uitofp"

    non_neg = opt_prop_def(UnitAttr, prop_name="nonNeg")


@irdl_op_definition
class ExtFOp(IRDLOperation):
    name = "arith.extf"

    input = operand_def(floatingPointLike)
    result = result_def(floatingPointLike)

    fastmath = opt_prop_def(FastMathFlagsAttr)

    def __init__(self, op: OperandArg, target_type: Attribute):
        super().__init__(operands=[op], result_types=[target_type])

    traits = traits_def(Pure())


@irdl_op_definition
class TruncFOp(IRDLOperation):
    name = "arith.truncf"

    input = operand_def(floatingPointLike)
    result = result_def(floatingPointLike)

    roundingmode = opt_prop_def(IntegerAttr)
    fastmath = opt_prop_def(FastMathFlagsAttr)

    def __init__(self, op: OperandArg, target_type: Attribute):
        super().__init__(operands=[op], result_types=[target_type])

    traits = traits_def(Pure())


@irdl_op_definition
class TruncIOp(IRDLOperation):
    name = "arith.trunci"

    input = operand_def(fixedWidthIntegerLike)
    result = result_def(fixedWidthIntegerLike)
    overflow_flags = prop_def(
        IntegerOverflowAttr,
        default_value=IntegerOverflowAttr("none"),
        prop_name="overflowFlags",
    )

    def __init__(
        self,
        op: OperandArg,
        target_type: Attribute,
        overflow: IntegerOverflowAttr = IntegerOverflowAttr("none"),
    ):
        super().__init__(
            operands=[op],
            properties={"overflowFlags": overflow},
            result_types=[target_type],
        )

    traits = traits_def(Pure())


@irdl_op_definition
class ExtSIOp(IRDLOperation):
    name = "arith.extsi"

    input = operand_def(fixedWidthIntegerLike)
    result = result_def(fixedWidthIntegerLike)

    def __init__(self, op: OperandArg, target_type: Attribute):
        super().__init__(operands=[op], result_types=[target_type])

    traits = traits_def(Pure())


@irdl_op_definition
class ExtUIOp(IRDLOperation):
    name = "arith.extui"

    input = operand_def(fixedWidthIntegerLike)
    result = result_def(fixedWidthIntegerLike)

    non_neg = opt_prop_def(UnitAttr, prop_name="nonNeg")

    def __init__(self, op: OperandArg, target_type: Attribute):
        super().__init__(operands=[op], result_types=[target_type])

    traits = traits_def(Pure())


class ArithConstantMaterializationInterface(ConstantMaterializationInterface):
    def materialize_constant(self, value: Attribute, type: Attribute) -> Operation:
        return cast(
            Operation,
            ConstantOp.build(properties={"value": value}, result_types=(type,)),
        )


# From here on forklift-declare wrote the classes, so don't edit them: see its import.sh.


@irdl_op_definition
class ConvertFOp(IRDLOperation):
    """Cast between floating-point types of the same bitwidth."""

    name = "arith.convertf"

    in_ = operand_def()
    out = result_def()
    roundingmode = opt_prop_def(IntegerAttr)
    fastmath = opt_prop_def(FastMathFlagsAttr)

    traits = traits_def(Pure())

    def __init__(
        self,
        in_: OperandArg,
        out_type: Attribute,
        *,
        roundingmode: IntegerAttr | None = None,
        fastmath: FastMathFlagsAttr | None = None,
    ):
        super().__init__(
            operands=[in_],
            result_types=[out_type],
            properties={"roundingmode": roundingmode, "fastmath": fastmath},
        )


@irdl_op_definition
class FlushDenormalsOp(IRDLOperation):
    """Flush denormal floating-point values to zero."""

    name = "arith.flush_denormals"

    operand = operand_def()
    result = result_def()
    fastmath = prop_def(FastMathFlagsAttr)

    traits = traits_def(Pure(), SameOperandsAndResultType())

    def __init__(self, operand: OperandArg, *, fastmath: FastMathFlagsAttr | None = None):
        super().__init__(
            operands=[operand],
            result_types=[SSAValue.get(operand).type],
            properties={"fastmath": fastmath},
        )


@irdl_op_definition
class IndexCastUIOp(IRDLOperation):
    """Unsigned cast between index and integer types."""

    name = "arith.index_castui"

    in_ = operand_def()
    out = result_def()
    non_neg = opt_prop_def(UnitAttr, prop_name="nonNeg")

    traits = traits_def(Pure())

    def __init__(self, in_: OperandArg, out_type: Attribute, *, non_neg: UnitAttr | None = None):
        super().__init__(operands=[in_], result_types=[out_type], properties={"nonNeg": non_neg})


@irdl_op_definition
class RemFOp(IRDLOperation):
    """Floating point division remainder operation."""

    name = "arith.remf"

    lhs = operand_def()
    rhs = operand_def()
    result = result_def()
    fastmath = prop_def(FastMathFlagsAttr)

    traits = traits_def(Pure(), SameOperandsAndResultType())

    def __init__(
        self,
        lhs: OperandArg,
        rhs: OperandArg,
        *,
        fastmath: FastMathFlagsAttr | None = None,
    ):
        super().__init__(
            operands=[lhs, rhs],
            result_types=[SSAValue.get(lhs).type],
            properties={"fastmath": fastmath},
        )


@irdl_op_definition
class ScalingExtFOp(IRDLOperation):
    """Upcasts input floats using provided scales values following OCP MXFP Spec."""

    name = "arith.scaling_extf"

    in_ = operand_def()
    scale = operand_def()
    out = result_def()
    fastmath = opt_prop_def(FastMathFlagsAttr)

    traits = traits_def(Pure())

    def __init__(
        self,
        in_: OperandArg,
        scale: OperandArg,
        out_type: Attribute,
        *,
        fastmath: FastMathFlagsAttr | None = None,
    ):
        super().__init__(
            operands=[in_, scale],
            result_types=[out_type],
            properties={"fastmath": fastmath},
        )


@irdl_op_definition
class ScalingTruncFOp(IRDLOperation):
    """Downcasts input floating point values using provided scales values following OCP MXFP Spec."""

    name = "arith.scaling_truncf"

    in_ = operand_def()
    scale = operand_def()
    out = result_def()
    roundingmode = opt_prop_def(IntegerAttr)
    fastmath = opt_prop_def(FastMathFlagsAttr)

    traits = traits_def(Pure())

    def __init__(
        self,
        in_: OperandArg,
        scale: OperandArg,
        out_type: Attribute,
        *,
        roundingmode: IntegerAttr | None = None,
        fastmath: FastMathFlagsAttr | None = None,
    ):
        super().__init__(
            operands=[in_, scale],
            result_types=[out_type],
            properties={"roundingmode": roundingmode, "fastmath": fastmath},
        )


@irdl_op_definition
class SubUIExtendedOp(IRDLOperation):
    """Extended unsigned integer subtraction operation returning difference and borrow bit."""

    name = "arith.subui_extended"

    lhs = operand_def()
    rhs = operand_def()
    diff = result_def()
    borrow = result_def()

    traits = traits_def(Pure())

    def __init__(self, lhs: OperandArg, rhs: OperandArg, borrow_type: Attribute):
        super().__init__(operands=[lhs, rhs], result_types=[SSAValue.get(lhs).type, borrow_type])


DECLARED_OPERATIONS = [
    ConvertFOp,
    FlushDenormalsOp,
    IndexCastUIOp,
    RemFOp,
    ScalingExtFOp,
    ScalingTruncFOp,
    SubUIExtendedOp,
]
# That was the last class from forklift-declare.


Arith = Dialect(
    "arith",
    [
        ConstantOp,
        # Integer-like
        AddiOp,
        AddUIExtendedOp,
        SubiOp,
        MuliOp,
        MulUIExtendedOp,
        MulSIExtendedOp,
        DivUIOp,
        DivSIOp,
        FloorDivSIOp,
        CeilDivSIOp,
        CeilDivUIOp,
        RemUIOp,
        RemSIOp,
        MinSIOp,
        MaxSIOp,
        MinUIOp,
        MaxUIOp,
        # Float-like
        AddfOp,
        SubfOp,
        MulfOp,
        DivfOp,
        NegfOp,
        # Comparison/Condition
        CmpiOp,
        CmpfOp,
        SelectOp,
        # Logical
        AndIOp,
        OrIOp,
        XOrIOp,
        # Shift
        ShLIOp,
        ShRUIOp,
        ShRSIOp,
        # Min/Max
        MinimumfOp,
        MinnumfOp,
        MaximumfOp,
        MaxnumfOp,
        # Casts
        BitcastOp,
        IndexCastOp,
        FPToSIOp,
        FPToUIOp,
        SIToFPOp,
        UIToFPOp,
        ExtFOp,
        TruncFOp,
        TruncIOp,
        ExtSIOp,
        ExtUIOp,
        *DECLARED_OPERATIONS,
    ],
    [
        FastMathFlagsAttr,
        IntegerOverflowAttr,
    ],
    [
        ArithConstantMaterializationInterface(),
    ],
)
