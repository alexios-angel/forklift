//! How control and values move between blocks and regions.

use forklift_ir::Context;
use forklift_ir::body::{OpRef, ValueId};
use forklift_ir::data::Type;
use forklift_ir::dialect::Dialect;
use forklift_ir::interfaces::Next::{After, Region};
use forklift_ir::interfaces::{Loop, Next, Passed, RegionBranch, RegionEnd};

use crate::checks::is_integer;

/// Has the operations answer the questions about branches, regions and loops.
pub fn add(dialect: &mut Dialect) {
    dialect.op_mut("br").interfaces.branch = Some(|cx, op, _| op.passes(cx, "targetOperands"));
    dialect.op_mut("producing_br").interfaces.branch = Some(|cx, op, number| {
        op.passes(cx, if number == 1 { "firstOperands" } else { "secondOperands" })
    });
    dialect.op_mut("internal_br").interfaces.branch = Some(|cx, op, number| match number {
        0 => op.passes(cx, "successOperands"),
        // The operation makes the first argument itself.
        _ => Passed { made: 1, ..op.passes(cx, "errorOperands") },
    });
    for (name, flow) in FLOWS {
        dialect.op_mut(name).interfaces.region_branch = Some(flow);
    }
    dialect.op_mut("loop_block_term").interfaces.region_end = Some(RegionEnd {
        operands: |_, _, next| if next == After { 1..2 } else { 0..1 },
        next: None,
    });
    dialect.op_mut("loop_types_compat").interfaces.looping = Some(types_loop);
    dialect.op_mut("destination_style_op").interfaces.destinations =
        Some(|cx, op| op.operand_range(cx, "outputs"));
}

/// Control goes through the only region once. The operands become the arguments, and what the end
/// of the region gives becomes the results.
const ONCE: RegionBranch = RegionBranch {
    entry: |_, _, _| vec![Region(0)],
    onward: |_, _, _| vec![After],
    operands: |_, op, _| 0..op.operands().len(),
    inputs,
    fits: |_, from, to| from == to,
    once: false,
};

const FLOWS: [(&str, RegionBranch); 9] = [
    ("any_cond", RegionBranch { once: true, ..ONCE }),
    ("loop_block", RegionBranch { onward: again, ..ONCE }),
    ("loop_types_compat", RegionBranch { onward: again, fits: integers_fit, ..ONCE }),
    (
        "region_if",
        RegionBranch {
            entry: |_, _, _| vec![Region(0), Region(1)],
            onward: |_, _, from| if from == 2 { vec![After] } else { vec![Region(2)] },
            once: true,
            ..ONCE
        },
    ),
    ("region_type_changer", RegionBranch { fits: |_, _, _| true, ..ONCE }),
    ("region_types_compat", RegionBranch { fits: integers_fit, ..ONCE }),
    ("store_with_a_region", RegionBranch { operands: |_, _, _| 0..0, ..ONCE }),
    (
        "store_with_a_loop_region",
        RegionBranch {
            entry: |_, _, _| vec![Region(0), After],
            onward: again,
            operands: |_, _, _| 0..0,
            ..ONCE
        },
    ),
    (
        "switch_with_no_break",
        RegionBranch { entry: |_, _, _| Vec::new(), onward: |_, _, _| Vec::new(), ..ONCE },
    ),
];

fn inputs(_: &Context, op: OpRef<'_>, next: Next) -> Vec<ValueId> {
    match next {
        After => op.results().collect(),
        Region(number) => op.entry_args(number).to_vec(),
    }
}

fn again(_: &Context, _: OpRef<'_>, _: usize) -> Vec<Next> {
    vec![Region(0), After]
}

fn integers_fit(cx: &Context, from: Type, to: Type) -> bool {
    from == to || is_integer(cx, from) && is_integer(cx, to)
}

fn types_loop(_: &Context, op: OpRef<'_>) -> Loop {
    let end = op.regions().first().and_then(|&body| op.body.last_op(op.body.entry(body)?));
    Loop {
        inits: 0..op.operands().len(),
        carried: op.entry_args(0).to_vec(),
        yielded: end.map_or(Vec::new(), |end| op.body.operands(end).collect()),
        gives_carried: true,
        ..Loop::default()
    }
}
