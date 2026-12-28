# Ported from xDSL (849fa62), xdsl/dialects/cf.py. See NOTICE.

"""The `cf` dialect: jumps between blocks.

Rust reads, writes and checks these operations. So what a class says about an operand or a result
gives the type of the field, and isn't checked again.
"""

from __future__ import annotations

from collections.abc import Sequence

from forklift.dialects.builtin import (
    AnySignlessIntegerType,
    DenseArrayBase,
    DenseIntElementsAttr,
    IndexType,
    IntegerType,
    StringAttr,
    i32,
)
from forklift.ir import Attribute, Block, Dialect, OperandArg, SSAValues
from forklift.irdl import (
    AttrSizedOperandSegments,
    IRDLOperation,
    Successor,
    irdl_op_definition,
    operand_def,
    opt_prop_def,
    prop_def,
    successor_def,
    traits_def,
    var_operand_def,
    var_successor_def,
)
from forklift.traits import IsTerminator, Pure


@irdl_op_definition
class AssertOp(IRDLOperation):
    """Assert operation with message attribute"""

    name = "cf.assert"

    arg = operand_def(IntegerType(1))
    msg = prop_def(StringAttr)

    def __init__(self, arg: OperandArg, msg: str | StringAttr):
        if isinstance(msg, str):
            msg = StringAttr(msg)
        super().__init__(
            operands=[arg],
            properties={"msg": msg},
        )


@irdl_op_definition
class BranchOp(IRDLOperation):
    """Branch operation"""

    name = "cf.br"

    arguments = var_operand_def()
    successor = successor_def()

    traits = traits_def(IsTerminator(), Pure())

    def __init__(self, dest: Block, *ops: OperandArg):
        super().__init__(operands=[ops], successors=[dest])


@irdl_op_definition
class ConditionalBranchOp(IRDLOperation):
    """Conditional branch operation"""

    name = "cf.cond_br"

    cond = operand_def(IntegerType(1))
    then_arguments = var_operand_def()
    else_arguments = var_operand_def()

    irdl_options = (AttrSizedOperandSegments(as_property=True),)

    then_block = successor_def()
    else_block = successor_def()

    branch_weights = opt_prop_def(DenseArrayBase.constr(i32))

    traits = traits_def(IsTerminator(), Pure())

    def __init__(
        self,
        cond: OperandArg,
        then_block: Block,
        then_ops: Sequence[OperandArg],
        else_block: Block,
        else_ops: Sequence[OperandArg],
    ):
        super().__init__(operands=[cond, then_ops, else_ops], successors=[then_block, else_block])


@irdl_op_definition
class SwitchOp(IRDLOperation):
    """Switch operation"""

    name = "cf.switch"

    case_values = opt_prop_def(DenseIntElementsAttr)

    flag = operand_def(IndexType | AnySignlessIntegerType)

    default_operands = var_operand_def()

    case_operands = var_operand_def()

    # Copied from AttrSizedSegments
    case_operand_segments = prop_def(DenseArrayBase.constr(i32))

    default_block = successor_def()

    case_blocks = var_successor_def()

    irdl_options = (AttrSizedOperandSegments(as_property=True),)

    traits = traits_def(IsTerminator(), Pure())

    def __init__(
        self,
        flag: OperandArg,
        default_block: Successor,
        default_operands: Sequence[OperandArg],
        case_values: DenseIntElementsAttr | None = None,
        case_blocks: Sequence[Successor] = [],
        case_operands: Sequence[Sequence[OperandArg]] = [],
        attr_dict: dict[str, Attribute] | None = None,
    ):
        case_operand_segments = tuple(len(o) for o in case_operands)
        c_operands: tuple[OperandArg, ...] = tuple(o for os in case_operands for o in os)
        operands = [flag, default_operands, c_operands]
        properties: dict[str, Attribute] = {
            "case_operand_segments": DenseArrayBase.from_list(i32, case_operand_segments)
        }
        if case_values:
            properties["case_values"] = case_values

        successors = [default_block, case_blocks]
        super().__init__(
            operands=operands,
            attributes=attr_dict,
            properties=properties,
            successors=successors,
        )

    @property
    def case_operand(self) -> tuple[SSAValues, ...]:
        cases: list[SSAValues] = []
        prev = 0
        for size in self.case_operand_segments.get_values():
            cases.append(SSAValues(self.case_operands[prev : prev + size]))
            prev += size

        return tuple(cases)


Cf = Dialect(
    "cf",
    [
        AssertOp,
        BranchOp,
        ConditionalBranchOp,
        SwitchOp,
    ],
    [],
)
