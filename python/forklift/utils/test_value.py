# Ported from xDSL (849fa62), xdsl/utils/test_value.py. See NOTICE.

from forklift.dialects.test import TestOp
from forklift.ir import AttributeCovT, OpResult


def create_ssa_value(t: AttributeCovT) -> OpResult[AttributeCovT]:
    op = TestOp(result_types=(t,))
    return op.results[0]  # pyright: ignore[reportReturnType]
