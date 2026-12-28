# Ported from xDSL (849fa62), xdsl/dialects/scf.py. See NOTICE.

"""The `scf` dialect: loops and conditions with regions.

Rust reads, writes and checks these operations. So what a class says about an operand or a result
gives the type of the field, and isn't checked again.
"""

from __future__ import annotations

from collections.abc import Sequence
from typing import ClassVar

from forklift.dialects.builtin import (
    AnySignlessIntegerType,
    ArrayAttr,
    DenseArrayBase,
    IndexType,
    IntegerType,
    TensorType,
    UnitAttr,
    i1,
    i64,
)
from forklift.dialects.utils import (
    AbstractYieldOperation,
)
from forklift.interfaces import LoopLikeOpInterface
from forklift.ir import (
    Attribute,
    Block,
    Dialect,
    OperandArg,
    Operation,
    Region,
    SSAValue,
)
from forklift.irdl import (
    AttrSizedOperandSegments,
    IRDLOperation,
    VarConstraint,
    irdl_op_definition,
    lazy_traits_def,
    operand_def,
    opt_prop_def,
    prop_def,
    region_def,
    traits_def,
    var_operand_def,
    var_region_def,
    var_result_def,
)
from forklift.traits import (
    HasParent,
    IsTerminator,
    NoTerminator,
    Pure,
    RecursivelySpeculatable,
    RecursiveMemoryEffect,
    ReturnLike,
    SingleBlockImplicitTerminator,
    ensure_terminator,
)


@irdl_op_definition
class WhileOp(IRDLOperation, LoopLikeOpInterface):
    name = "scf.while"
    arguments = var_operand_def()

    res = var_result_def()
    before_region = region_def("single_block")
    after_region = region_def("single_block")

    traits = traits_def(RecursiveMemoryEffect())

    def __init__(
        self,
        arguments: Sequence[OperandArg],
        result_types: Sequence[Attribute],
        before_region: Region | Sequence[Operation] | Sequence[Block],
        after_region: Region | Sequence[Operation] | Sequence[Block],
    ):
        super().__init__(
            operands=[arguments],
            result_types=[result_types],
            regions=[before_region, after_region],
        )

    def get_loop_regions(self) -> Sequence[Region]:
        return (self.before_region, self.after_region)


@irdl_op_definition
class YieldOp(AbstractYieldOperation[Attribute]):
    name = "scf.yield"

    traits = lazy_traits_def(
        lambda: (
            IsTerminator(),
            HasParent(ForOp, IfOp, ExecuteRegionOp, WhileOp, IndexSwitchOp),
            Pure(),
            ReturnLike(),
        )
    )


@irdl_op_definition
class ExecuteRegionOp(IRDLOperation):
    """
    Operation that executes its region exactly once.
    See external [documentation](https://mlir.llvm.org/docs/Dialects/SCFDialect/#scfexecute_region-scfexecuteregionop).
    """

    name = "scf.execute_region"

    outs = var_result_def()
    region = region_def()
    no_inline = opt_prop_def(UnitAttr)

    traits = traits_def(RecursiveMemoryEffect())

    def __init__(
        self,
        result_types: Sequence[Attribute],
        region: Region,
        attr_dict: dict[str, Attribute] | None = None,
    ):
        super().__init__(result_types=(result_types,), regions=(region,), attributes=attr_dict)


@irdl_op_definition
class IfOp(IRDLOperation):
    name = "scf.if"
    output = var_result_def()
    cond = operand_def(i1)

    true_region = region_def("single_block")
    # MLIR says too that there are always two. One without blocks isn't written.
    false_region = region_def()

    traits = traits_def(
        SingleBlockImplicitTerminator(YieldOp),
        RecursiveMemoryEffect(),
        RecursivelySpeculatable(),
    )

    def __init__(
        self,
        cond: OperandArg,
        return_types: Sequence[Attribute],
        true_region: Region | Sequence[Block] | Sequence[Operation],
        false_region: Region | Sequence[Block] | Sequence[Operation] | None = None,
        attr_dict: dict[str, Attribute] | None = None,
    ):
        if false_region is None:
            false_region = Region()

        super().__init__(
            operands=[cond],
            result_types=[return_types],
            regions=[true_region, false_region],
            attributes=attr_dict,
        )


@irdl_op_definition
class ForOp(IRDLOperation, LoopLikeOpInterface):
    name = "scf.for"

    T: ClassVar = VarConstraint.get("T", IndexType | AnySignlessIntegerType)

    lb = operand_def(T)
    ub = operand_def(T)
    step = operand_def(T)

    iter_args = var_operand_def()

    res = var_result_def()

    body = region_def("single_block")

    unsigned_cmp = opt_prop_def(UnitAttr, prop_name="unsignedCmp")

    traits = traits_def(
        SingleBlockImplicitTerminator(YieldOp),
        RecursiveMemoryEffect(),
    )

    def __init__(
        self,
        lb: OperandArg,
        ub: OperandArg,
        step: OperandArg,
        iter_args: Sequence[OperandArg],
        body: Region | Sequence[Operation] | Sequence[Block] | Block,
    ):
        if isinstance(body, Block):
            body = [body]

        super().__init__(
            operands=[lb, ub, step, iter_args],
            result_types=[[SSAValue.get(a).type for a in iter_args]],
            regions=[body],
        )

    def get_loop_regions(self) -> Sequence[Region]:
        return (self.body,)


@irdl_op_definition
class ParallelOp(IRDLOperation):
    name = "scf.parallel"
    lowerBound = var_operand_def(IndexType)
    upperBound = var_operand_def(IndexType)
    step = var_operand_def(IndexType)
    initVals = var_operand_def()
    res = var_result_def()

    body = region_def("single_block")

    irdl_options = (AttrSizedOperandSegments(as_property=True),)

    traits = lazy_traits_def(
        lambda: (
            SingleBlockImplicitTerminator(ReduceOp),
            RecursiveMemoryEffect(),
        )
    )

    def __init__(
        self,
        lower_bounds: Sequence[OperandArg],
        upper_bounds: Sequence[OperandArg],
        steps: Sequence[OperandArg],
        body: Region | Sequence[Block] | Sequence[Operation],
        init_vals: Sequence[OperandArg] = (),
    ):
        super().__init__(
            operands=[lower_bounds, upper_bounds, steps, init_vals],
            regions=[body],
            result_types=[[SSAValue.get(a).type for a in init_vals]],
        )


@irdl_op_definition
class ReduceOp(IRDLOperation):
    name = "scf.reduce"
    args = var_operand_def()

    reductions = var_region_def("single_block")

    traits = lazy_traits_def(
        lambda: (
            RecursiveMemoryEffect(),
            HasParent(ParallelOp),
            IsTerminator(),
        )
    )

    def __init__(
        self,
        args: Sequence[OperandArg] = (),
        regions: Sequence[Region] = (),
    ):
        super().__init__(operands=(args,), regions=(regions,))


@irdl_op_definition
class ReduceReturnOp(IRDLOperation):
    name = "scf.reduce.return"
    result = operand_def()

    traits = traits_def(HasParent(ReduceOp), IsTerminator(), Pure())

    def __init__(self, result: OperandArg):
        super().__init__(operands=[result])


@irdl_op_definition
class ConditionOp(IRDLOperation):
    name = "scf.condition"
    condition = operand_def(IntegerType(1))
    args = var_operand_def()

    traits = traits_def(HasParent(WhileOp), IsTerminator(), Pure())

    def __init__(
        self,
        condition: OperandArg,
        *args: OperandArg,
    ):
        super().__init__(operands=(condition, args))


@irdl_op_definition
class IndexSwitchOp(IRDLOperation):
    name = "scf.index_switch"

    arg = operand_def(IndexType)
    cases = prop_def(DenseArrayBase.constr(i64))

    output = var_result_def()

    default_region = region_def("single_block")
    case_regions = var_region_def("single_block")

    traits = traits_def(RecursiveMemoryEffect(), SingleBlockImplicitTerminator(YieldOp))

    def __init__(
        self,
        arg: OperandArg,
        cases: DenseArrayBase,
        default_region: Region,
        case_regions: Sequence[Region],
        result_types: Sequence[Attribute],
        attr_dict: dict[str, Attribute] | None = None,
    ):
        properties = {
            "cases": cases,
        }

        super().__init__(
            operands=(arg,),
            attributes=attr_dict,
            properties=properties,
            regions=(default_region, case_regions),
            result_types=(result_types,),
        )


# From here on forklift-declare wrote the classes, so don't edit them: see its import.sh.


@irdl_op_definition
class ForallOp(IRDLOperation):
    """Evaluate a block multiple times in parallel."""

    name = "scf.forall"

    dynamic_lower_bound = var_operand_def(IndexType)
    dynamic_upper_bound = var_operand_def(IndexType)
    dynamic_step = var_operand_def(IndexType)
    outputs = var_operand_def(TensorType)
    results_ = var_result_def()
    static_lower_bound = prop_def(DenseArrayBase, prop_name="staticLowerBound")
    static_upper_bound = prop_def(DenseArrayBase, prop_name="staticUpperBound")
    static_step = prop_def(DenseArrayBase, prop_name="staticStep")
    mapping = opt_prop_def(ArrayAttr)
    region = region_def("single_block")

    irdl_options = (AttrSizedOperandSegments(as_property=True),)

    traits = lazy_traits_def(
        lambda: (RecursiveMemoryEffect(), SingleBlockImplicitTerminator(InParallelOp)),
    )

    def __init__(
        self,
        dynamic_lower_bound: Sequence[OperandArg],
        dynamic_upper_bound: Sequence[OperandArg],
        dynamic_step: Sequence[OperandArg],
        outputs: Sequence[OperandArg],
        result_types: Sequence[Attribute],
        region: Region | Sequence[Block] | Sequence[Operation],
        *,
        static_lower_bound: DenseArrayBase,
        static_upper_bound: DenseArrayBase,
        static_step: DenseArrayBase,
        mapping: ArrayAttr | None = None,
    ):
        super().__init__(
            operands=[dynamic_lower_bound, dynamic_upper_bound, dynamic_step, outputs],
            result_types=[result_types],
            properties={
                "staticLowerBound": static_lower_bound,
                "staticUpperBound": static_upper_bound,
                "staticStep": static_step,
                "mapping": mapping,
            },
            regions=[region],
        )
        for trait in self.get_traits_of_type(SingleBlockImplicitTerminator):
            ensure_terminator(self, trait)


@irdl_op_definition
class InParallelOp(IRDLOperation):
    """Terminates a `forall` block."""

    name = "scf.forall.in_parallel"

    region = region_def("single_block")

    traits = lazy_traits_def(
        lambda: (Pure(), IsTerminator(), ReturnLike(), HasParent(ForallOp), NoTerminator()),
    )

    def __init__(self, region: Region | Sequence[Block] | Sequence[Operation]):
        super().__init__(regions=[region])


DECLARED_OPERATIONS = [ForallOp, InParallelOp]
# That was the last class from forklift-declare.


Scf = Dialect(
    "scf",
    [
        IfOp,
        ForOp,
        YieldOp,
        ExecuteRegionOp,
        ConditionOp,
        ParallelOp,
        ReduceOp,
        ReduceReturnOp,
        WhileOp,
        IndexSwitchOp,
        *DECLARED_OPERATIONS,
    ],
    [],
)
