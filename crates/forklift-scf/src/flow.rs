//! How control and values move through the regions of `scf`, and how often loops run.

use forklift_arith::{AddIOp, IntegerOverflowFlags};
use forklift_ir::Context;
use forklift_ir::body::{Body, OpRef, ValueId};
use forklift_ir::data::Attr;
use forklift_ir::dialect::Dialect;
use forklift_ir::effects::Early;
use forklift_ir::int::Int;
use forklift_ir::interfaces::Next::{After, Region};
use forklift_ir::interfaces::{Loop, Next, RegionBranch, RegionEnd};
use forklift_ir::rewrite::Folded;

use crate::{ForOp, ForallOp, IfOp, IndexSwitchOp, WhileOp, YieldOp};

/// Has the operations answer the questions about regions and loops.
pub fn add(dialect: &mut Dialect) {
    for (name, flow) in FLOWS {
        dialect.op_mut(name).interfaces.region_branch = Some(flow);
    }
    dialect.op_mut("condition").interfaces.region_end = Some(RegionEnd {
        operands: |_, op, _| 1..op.operands().len(),
        next: Some(|_, _, known| if_known(known[0], &[Region(1), After])),
    });
    // What is reduced doesn't go anywhere as it is.
    dialect.op_mut("reduce").interfaces.region_end =
        Some(RegionEnd { operands: |_, _, _| 0..0, next: None });
    dialect.op_mut("for").interfaces.looping = Some(for_loop);
    // With other steps the counter could miss the end and wrap around, for ever.
    dialect.op_mut("for").interfaces.early = Some(|cx, op| {
        let step = op.body.constant(cx, ForOp(op).step()).and_then(|step| cx.as_i64(step));
        if step == Some(1) { Early::IfInside } else { Early::No }
    });
    dialect.op_mut("while").interfaces.looping = Some(while_loop);
    dialect.op_mut("forall").interfaces.looping = Some(forall_loop);
    dialect.op_mut("parallel").interfaces.looping =
        Some(|_, op| Loop { counters: op.entry_args(0).to_vec(), ..Loop::default() });
    dialect.op_mut("forall").interfaces.destinations =
        Some(|cx, op| op.operand_range(cx, "outputs"));
}

/// A region without values of its own, and results that come from the ends of the regions.
const PLAIN: RegionBranch = RegionBranch {
    entry: |_, op, _| (0..op.regions().len()).map(Region).collect(),
    onward: |_, _, _| vec![After],
    operands: |_, _, _| 0..0,
    inputs: |_, op, next| if next == After { op.results().collect() } else { Vec::new() },
    fits: |_, from, to| from == to,
    once: false,
};

const FLOWS: [(&str, RegionBranch); 7] = [
    ("execute_region", PLAIN),
    ("if", RegionBranch { entry: after_condition, once: true, ..PLAIN }),
    ("index_switch", RegionBranch { entry: after_choice, once: true, ..PLAIN }),
    (
        "for",
        RegionBranch {
            entry: |cx, op, _| match rounds(cx, op) {
                Some(rounds) if rounds.is_zero() => vec![After],
                Some(_) => vec![Region(0)],
                None => vec![Region(0), After],
            },
            onward: |cx, op, _| match rounds(cx, op) {
                Some(rounds) if rounds.is_one() => vec![After],
                _ => vec![Region(0), After],
            },
            operands: |_, op, _| 3..op.operands().len(),
            inputs: |_, op, next| match next {
                After => op.results().collect(),
                Region(_) => op.entry_args(0).iter().skip(1).copied().collect(),
            },
            ..PLAIN
        },
    ),
    (
        "while",
        RegionBranch {
            entry: |_, _, _| vec![Region(0)],
            onward: |_, _, from| if from == 1 { vec![Region(0)] } else { vec![After, Region(1)] },
            operands: |_, op, _| 0..op.operands().len(),
            inputs: |_, op, next| match next {
                After => op.results().collect(),
                Region(number) => op.entry_args(number).to_vec(),
            },
            ..PLAIN
        },
    ),
    // The body is for all threads at once, so control doesn't come back to it. The results come
    // from what the threads put together, and not along with control.
    ("forall", RegionBranch { entry: |_, _, _| vec![Region(0), After], inputs: none, ..PLAIN }),
    (
        "parallel",
        RegionBranch {
            entry: |_, _, _| vec![Region(0), After],
            onward: |_, _, _| vec![Region(0), After],
            inputs: none,
            ..PLAIN
        },
    ),
];

fn none(_: &Context, _: OpRef<'_>, _: Next) -> Vec<ValueId> {
    Vec::new()
}

/// The operation that ends a region's first block.
pub fn end(op: OpRef<'_>, region: usize) -> Option<OpRef<'_>> {
    let entry = op.body.entry(*op.regions().get(region)?)?;
    Some(op.body.op(op.body.last_op(entry)?))
}

/// The first way if a condition is true, the second if it is false, and both if it isn't known.
fn if_known(condition: Option<Attr>, ways: &[Next; 2]) -> Vec<Next> {
    match condition {
        Some(Attr::TRUE) => vec![ways[0]],
        Some(Attr::FALSE) => vec![ways[1]],
        _ => ways.to_vec(),
    }
}

fn after_condition(_: &Context, op: OpRef<'_>, known: &[Option<Attr>]) -> Vec<Next> {
    let has_else = op.body.entry(IfOp(op).else_region()).is_some();
    if_known(known[0], &[Region(0), if has_else { Region(1) } else { After }])
}

/// Region 0 is for all that no case is about.
fn after_choice(cx: &Context, op: OpRef<'_>, known: &[Option<Attr>]) -> Vec<Next> {
    let Some(number) = known[0].and_then(|number| cx.as_i64(number)) else {
        return (0..op.regions().len()).map(Region).collect();
    };
    let case = IndexSwitchOp(op).cases(cx).iter().position(|&case| case == number);
    vec![Region(case.map_or(0, |case| case + 1))]
}

/// What the end of a region gives, if it is a `scf.yield`.
fn yielded(cx: &Context, op: OpRef<'_>, region: usize) -> Vec<ValueId> {
    let end = end(op, region).and_then(|end| YieldOp::view(cx, end));
    end.map_or(Vec::new(), |end| end.results().collect())
}

fn for_loop(cx: &Context, op: OpRef<'_>) -> Loop {
    let args = op.entry_args(0);
    let (counters, carried) = args.split_at(args.len().min(1));
    Loop {
        counters: counters.to_vec(),
        counts_in_integers: true,
        inits: 3..op.operands().len(),
        carried: carried.to_vec(),
        yielded: yielded(cx, op, 0),
        gives_carried: true,
    }
}

fn while_loop(cx: &Context, op: OpRef<'_>) -> Loop {
    Loop {
        inits: 0..WhileOp(op).inits().len(),
        carried: op.entry_args(0).to_vec(),
        yielded: yielded(cx, op, 1),
        ..Loop::default()
    }
}

fn forall_loop(cx: &Context, op: OpRef<'_>) -> Loop {
    let args = op.entry_args(0);
    let (counters, carried) = args.split_at(rank(cx, op).min(args.len()));
    Loop {
        counters: counters.to_vec(),
        inits: op.operand_range(cx, "outputs"),
        carried: carried.to_vec(),
        ..Loop::default()
    }
}

/// How many numbers a `scf.forall` counts at once.
pub fn rank(cx: &Context, op: OpRef<'_>) -> usize {
    ForallOp(op).static_lower_bound(cx).len()
}

fn rounds(cx: &Context, op: OpRef<'_>) -> Option<Int> {
    let op = ForOp(op);
    let bounds = [op.lower_bound(), op.upper_bound(), op.step()].map(Folded::Value);
    trip_count(cx, op.0.body, bounds, !op.unsigned_cmp(cx))
}

/// How many rounds a loop makes from the first number up to the second by steps of the third, if
/// that is known. It follows `constantTripCount` in `mlir/lib/Dialect/Utils/StaticValueUtils.cpp`.
#[must_use]
pub fn trip_count(
    cx: &Context,
    body: &Body,
    [from, to, step]: [Folded; 3],
    is_signed: bool,
) -> Option<Int> {
    let ty = match from {
        Folded::Value(value) => Some(body.type_of(value)),
        Folded::Attr(attr) => cx.attr_type(attr),
    };
    let width = ty.and_then(|ty| cx.width(ty)).unwrap_or(64);
    if from == to {
        return Some(Int::new(width, 0));
    }
    if number_of(cx, body, from).is_some_and(Int::is_zero) && to == step {
        return Some(Int::new(width, 1));
    }
    let by = number_of(cx, body, step);
    // With steps of zero it runs never or for ever.
    if by.is_some_and(Int::is_zero) {
        return None;
    }
    let way = way_between(cx, body, [from, to], is_signed)?;
    if way.is_zero() {
        return Some(way);
    }
    let by = by.filter(|by| !is_signed || !by.is_negative())?;
    let whole = way.div_unsigned(by)?;
    let is_whole = way.rem_unsigned(by)?.is_zero();
    Some(if is_whole { whole } else { whole.add(&Int::new(whole.width(), 1)) })
}

fn number_of<'a>(cx: &'a Context, body: &Body, bound: Folded) -> Option<&'a Int> {
    match bound {
        Folded::Value(value) => cx.as_int(body.constant(cx, value)?),
        Folded::Attr(attr) => cx.as_int(attr),
    }
}

/// How far it is up from one number to another, if that is known. Zero if the other isn't larger.
fn way_between(cx: &Context, body: &Body, [from, to]: [Folded; 2], is_signed: bool) -> Option<Int> {
    let known = [from, to].map(|bound| number_of(cx, body, bound));
    let (way, is_up) = match known {
        [Some(first), Some(last)] if is_signed => (last.sub(first), last.cmp_signed(first).is_gt()),
        [Some(first), Some(last)] => (last.sub(first), last.cmp_unsigned(first).is_gt()),
        [None, None] => {
            let way = added_between(cx, body, from, to, is_signed)?;
            let is_up = !is_signed || !way.is_negative();
            (way, is_up)
        }
        _ => return None,
    };
    Some(if is_up { way } else { Int::new(way.width(), 0) })
}

/// The constant that is added to `from` to get `to`, if that doesn't wrap around.
fn added_between(
    cx: &Context,
    body: &Body,
    from: Folded,
    to: Folded,
    is_signed: bool,
) -> Option<Int> {
    let (Folded::Value(from), Folded::Value(to)) = (from, to) else { return None };
    let sum = AddIOp::view(cx, body.op(body.maker(to)?))?;
    let needed = if is_signed { IntegerOverflowFlags::NSW } else { IntegerOverflowFlags::NUW };
    let fits = sum.lhs() == from && sum.overflow_flags(cx).has(needed);
    fits.then(|| cx.as_int(body.constant(cx, sum.rhs())?).cloned())?
}
