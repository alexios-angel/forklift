//! Simpler jumps.
//!
//! The rules are those of `mlir/lib/Dialect/ControlFlow/IR/ControlFlowOps.cpp` of LLVM 23.1.4, in
//! their order.

use forklift_arith as arith;
use forklift_ir::Context;
use forklift_ir::body::{BlockId, Body, OpId, OpRef, OpState, Place, ValueId};
use forklift_ir::data::{Attr, Type, TypeData};
use forklift_ir::int::Int;
use forklift_ir::rewrite::{Pattern, Rewriter};
use forklift_ub::UnreachableOp;

use crate::case_values;
use crate::ops::{AssertOp, BranchOp, CondBranchOp, SwitchOp};

type Rule = fn(&mut Rewriter<'_>, OpId) -> Option<()>;

/// The operation that each rule looks at, its name, and the rule.
const RULES: [(&str, &str, Rule); 15] = [
    ("assert", "AssertTrue", erase_true_assert),
    ("br", "BranchToSinglePredecessor", merge_with_next),
    ("br", "BranchPassThrough", |rw, op| {
        let to = collapse(rw, &jump(rw.cx, rw.op(op), 0))?;
        branch(rw, op, &to)
    }),
    ("cond_br", "SimplifyConstCondBranchPred", |rw, op| {
        let known = rw.body.constant(rw.cx, rw.body.operand(op, 0))?;
        let is_true = !rw.cx.as_int(known)?.is_zero();
        branch_as(rw, op, usize::from(!is_true))
    }),
    ("cond_br", "SimplifyPassThroughCondBranch", collapse_both),
    ("cond_br", "SimplifyCondBranchIdenticalSuccessors", select_what_differs),
    ("cond_br", "SimplifyCondBranchFromCondBranchOnSameCondition", same_condition_again),
    ("cond_br", "CondBranchTruthPropagation", condition_is_known_after),
    ("cond_br", "DropUnreachableCondBranch", avoid_unreachable),
    ("switch", "SwitchWithOnlyDefault", |rw, op| {
        rw.op(op).successors()[1..].is_empty().then(|| branch_as(rw, op, 0))?
    }),
    ("switch", "SwitchCasesThatMatchDefault", |rw, op| {
        let default = jump(rw.cx, rw.op(op), 0);
        keep_cases(rw, op, |_, to| *to != default)
    }),
    ("switch", "ConstSwitchValue", |rw, op| {
        let known = rw.body.constant(rw.cx, rw.body.operand(op, 0))?;
        take_case(rw, op, known)
    }),
    ("switch", "PassThroughSwitch", collapse_cases),
    ("switch", "SwitchFromSwitchOnSameCondition", same_switch_again),
    ("switch", "SwitchFromDefaultSwitchOnSameCondition", switch_after_default),
];

/// The patterns for each operation.
pub fn patterns() -> impl Iterator<Item = (&'static str, Pattern)> {
    let make = |(op, name, rule)| (op, Pattern::new(name, &format!("cf.{op}"), rule));
    RULES.into_iter().map(make)
}

/// Where control goes, and the values that go with it.
#[derive(Clone, PartialEq, Eq)]
struct Jump {
    to: BlockId,
    values: Vec<ValueId>,
}

fn jump(cx: &Context, op: OpRef<'_>, number: usize) -> Jump {
    let passed = op.passed_to(cx, number).map_or(0..0, |passed| passed.operands);
    Jump { to: op.successors()[number], values: op.operands_in(passed).collect() }
}

/// Replaces a jump by one that always goes to the same block.
fn branch(rw: &mut Rewriter<'_>, op: OpId, jump: &Jump) -> Option<()> {
    let state = BranchOp::make(rw.cx, rw.body.loc(op), &jump.values, jump.to);
    rw.replace_with(op, state);
    Some(())
}

/// Replaces a jump by one that always goes where it can go with this number.
fn branch_as(rw: &mut Rewriter<'_>, op: OpId, number: usize) -> Option<()> {
    let to = jump(rw.cx, rw.op(op), number);
    branch(rw, op, &to)
}

/// The blocks with a jump to this one, each as often as it can jump there.
fn predecessors(body: &Body, block: BlockId) -> Vec<BlockId> {
    let region = body.region_of(block).expect("a block in a region");
    let jumps = |from| body.block_successors(from).iter().filter(|&&to| to == block);
    body.region_blocks(region).flat_map(|from| jumps(from).map(move |_| from)).collect()
}

/// The operation that ends the only block with a jump to this one, if it jumps there in one way.
fn only_jump_to(body: &Body, block: BlockId) -> Option<OpId> {
    let [from] = predecessors(body, block)[..] else { return None };
    body.last_op(from)
}

fn only_op(body: &Body, block: BlockId) -> Option<OpId> {
    body.first_op(block).filter(|&first| body.last_op(block) == Some(first))
}

/// Where a block leads that ends with `cf.br`.
fn branch_from(rw: &Rewriter<'_>, block: BlockId) -> Option<BlockId> {
    BranchOp::view(rw.cx, rw.op(rw.body.last_op(block)?)).map(|next| next.0.successors()[0])
}

/// Where a jump leads in the end, if it goes to a block that does nothing but jump on.
fn collapse(rw: &Rewriter<'_>, first: &Jump) -> Option<Jump> {
    let next = only_op(rw.body, first.to)?;
    let to = branch_from(rw, first.to)?;
    let args = rw.body.args(first.to);
    if args.iter().any(|&arg| rw.body.uses(arg).any(|(user, _)| user != next)) {
        return None;
    }
    // Jumps in a circle have no end.
    let mut seen = vec![first.to];
    let mut at = Some(to);
    while let Some(block) = at {
        if seen.contains(&block) {
            return None;
        }
        seen.push(block);
        at = branch_from(rw, block);
    }
    let given = |value: ValueId| {
        let number = args.iter().position(|&arg| arg == value);
        number.map_or(value, |number| first.values[number])
    };
    Some(Jump { to, values: rw.body.operands(next).map(given).collect() })
}

fn erase_true_assert(rw: &mut Rewriter<'_>, op: OpId) -> Option<()> {
    let argument = AssertOp::view(rw.cx, rw.op(op))?.arg();
    let known = rw.body.constant(rw.cx, argument)?;
    if rw.cx.as_int(known)?.is_zero() {
        return None;
    }
    rw.erase(op);
    Some(())
}

// ---- One way ------------------------------------------------------------------------------------

/// Joins a block with the next one if no other jumps there.
fn merge_with_next(rw: &mut Rewriter<'_>, op: OpId) -> Option<()> {
    let Jump { to, values } = jump(rw.cx, rw.op(op), 0);
    let here = rw.body.block_of(op)?;
    let is_own = |value: &ValueId| rw.body.args(to).contains(value);
    if to == here || predecessors(rw.body, to).len() != 1 || values.iter().any(is_own) {
        return None;
    }
    rw.erase(op);
    rw.inline_block(to, Place::End(here), &values);
    Some(())
}

/// Uses a value for an argument of a block if each jump to the block passes this value.
pub fn use_what_all_pass(rw: &mut Rewriter<'_>, op: OpId) -> Option<()> {
    let is_jump = rw.cx.op_def(rw.body.name(op)).is_some_and(|def| def.interfaces.branch.is_some());
    if !is_jump {
        return None;
    }
    let blocks = rw.op(op).successors().to_vec();
    let changed = blocks.into_iter().map(|block| use_what_block_gets(rw, block));
    changed.reduce(|one, other| one | other)?.then_some(())
}

fn use_what_block_gets(rw: &mut Rewriter<'_>, block: BlockId) -> bool {
    let from = predecessors(rw.body, block);
    let mut changed = false;
    if from.len() < 2 {
        return false;
    }
    for (number, arg) in rw.body.args(block).to_vec().into_iter().enumerate() {
        let value = passed_by_all(rw, &from, block, number).filter(|&value| value != arg);
        if let Some(value) = value.filter(|_| !rw.body.is_unused(arg)) {
            rw.replace_uses(arg, value);
            changed = true;
        }
    }
    changed
}

fn passed_by_all(
    rw: &Rewriter<'_>,
    from: &[BlockId],
    block: BlockId,
    number: usize,
) -> Option<ValueId> {
    let ends = from.iter().filter_map(|&from| rw.body.last_op(from)).map(|end| rw.op(end));
    let ways = ends.flat_map(|op| (0..op.successors().len()).map(move |at| (op, at)));
    let mut given = ways.filter(|&(op, at)| op.successors()[at] == block).map(|(op, at)| {
        let passed = op.passed_to(rw.cx, at)?;
        // Nobody else can use a value that the jump itself makes.
        op.operands_in(passed.operands).nth(number.checked_sub(passed.made)?)
    });
    let first = given.next()??;
    given.all(|value| value == Some(first)).then_some(first)
}

// ---- Two ways -----------------------------------------------------------------------------------

fn both(rw: &Rewriter<'_>, op: OpId) -> [Jump; 2] {
    [0, 1].map(|number| jump(rw.cx, rw.op(op), number))
}

fn collapse_both(rw: &mut Rewriter<'_>, op: OpId) -> Option<()> {
    let old = both(rw, op);
    let new = [0, 1].map(|number| collapse(rw, &old[number]));
    if new.iter().all(Option::is_none) {
        return None;
    }
    let [yes, no] = [0, 1].map(|number| new[number].as_ref().unwrap_or(&old[number]));
    let (cx, loc, condition) = (rw.cx, rw.body.loc(op), rw.body.operand(op, 0));
    let mut state = CondBranchOp::make(cx, loc, condition, &yes.values, &no.values, yes.to, no.to);
    if let Some(weights) = rw.op(op).attr(cx, "branch_weights") {
        state = state.set(cx, "branch_weights", weights);
    }
    rw.replace_with(op, state);
    Some(())
}

/// Jumps to one block either way, and selects the values that differ.
fn select_what_differs(rw: &mut Rewriter<'_>, op: OpId) -> Option<()> {
    let [yes, no] = both(rw, op);
    if yes.to != no.to {
        return None;
    }
    let here = rw.body.block_of(op)?;
    let is_alone = || predecessors(rw.body, yes.to).iter().all(|&from| from == here);
    if yes.values != no.values && !is_alone() {
        return None;
    }
    let pairs = yes.values.iter().zip(&no.values);
    let values = pairs.map(|(&a, &b)| if a == b { a } else { select(rw, op, a, b) }).collect();
    branch(rw, op, &Jump { to: yes.to, values })
}

/// One value or the other, by the condition of a jump.
fn select(rw: &mut Rewriter<'_>, op: OpId, yes: ValueId, no: ValueId) -> ValueId {
    let (condition, ty) = (rw.body.operand(op, 0), rw.body.type_of(yes));
    let select = arith::SelectOp::make(rw.cx, rw.body.loc(op), condition, yes, no, ty);
    let select = rw.insert(select);
    rw.body.result(select, 0)
}

/// After a jump on a condition, the same condition is known.
fn same_condition_again(rw: &mut Rewriter<'_>, op: OpId) -> Option<()> {
    let here = rw.body.block_of(op)?;
    let before = CondBranchOp::view(rw.cx, rw.op(only_jump_to(rw.body, here)?))?;
    if before.condition() != rw.body.operand(op, 0) {
        return None;
    }
    let number = usize::from(before.0.successors()[0] != here);
    branch_as(rw, op, number)
}

/// Uses `true` and `false` for the condition in the blocks that only one way leads to.
fn condition_is_known_after(rw: &mut Rewriter<'_>, op: OpId) -> Option<()> {
    let after_yes = condition_is_known_in(rw, op, 0);
    let after_no = condition_is_known_in(rw, op, 1);
    (after_yes || after_no).then_some(())
}

fn condition_is_known_in(rw: &mut Rewriter<'_>, op: OpId, number: usize) -> bool {
    let block = rw.op(op).successors()[number];
    let is_in = |&(user, _): &(OpId, usize)| rw.body.block_of(user) == Some(block);
    let uses: Vec<_> = rw.body.uses(rw.body.operand(op, 0)).filter(is_in).collect();
    if uses.is_empty() || only_jump_to(rw.body, block).is_none() {
        return false;
    }
    let value = rw.cx.int(Type::I1, i64::from(number == 0));
    let constant = arith::ConstantOp::make(rw.cx, rw.body.loc(op), Type::I1, value);
    let constant = rw.insert(constant);
    let constant = rw.body.result(constant, 0);
    for (user, at) in uses {
        rw.modify(user, |body| body.set_operand(user, at, constant));
    }
    true
}

/// A program never jumps to a block that says so.
fn avoid_unreachable(rw: &mut Rewriter<'_>, op: OpId) -> Option<()> {
    let is_never = |&number: &usize| {
        let only = only_op(rw.body, rw.op(op).successors()[number]);
        only.is_some_and(|only| UnreachableOp::view(rw.cx, rw.op(only)).is_some())
    };
    let number = [0, 1].into_iter().find(is_never)?;
    branch_as(rw, op, 1 - number)
}

// ---- Many ways ----------------------------------------------------------------------------------

/// The value of each case, and where it goes.
fn cases(rw: &Rewriter<'_>, op: OpId) -> Option<Vec<(Attr, Jump)>> {
    let values = case_values(rw.cx, rw.op(op))?;
    let with_jump = |(at, value)| (value, jump(rw.cx, rw.op(op), at + 1));
    Some(values.into_iter().enumerate().map(with_jump).collect())
}

/// The values of cases in one attribute.
fn vector_of(cx: &Context, element: Type, cases: &[(Attr, Jump)]) -> Attr {
    let bytes = cases.iter().filter_map(|(value, _)| cx.as_int(*value)).flat_map(Int::to_bytes);
    let shape = Box::new([i64::try_from(cases.len()).unwrap_or(i64::MAX)]);
    let ty = cx.ty(TypeData::Vector { shape, scalable: Box::new([false]), element });
    cx.dense(ty, bytes.collect())
}

/// Replaces a switch by one with the same flag.
fn new_switch(
    rw: &mut Rewriter<'_>,
    op: OpId,
    default: &Jump,
    cases: &[(Attr, Jump)],
) -> Option<()> {
    let (cx, flag) = (rw.cx, rw.body.operand(op, 0));
    let size = |values: &Vec<ValueId>| i32::try_from(values.len()).unwrap_or(i32::MAX);
    let sizes: Vec<_> = cases.iter().map(|(_, to)| size(&to.values)).collect();
    let blocks: Vec<_> = cases.iter().map(|(_, to)| to.to).collect();
    let values: Vec<_> = cases.iter().flat_map(|(_, to)| to.values.clone()).collect();
    let mut state: OpState = SwitchOp::make(
        cx,
        rw.body.loc(op),
        flag,
        &default.values,
        &values,
        cx.i32_array(&sizes),
        default.to,
        &blocks,
    );
    if !cases.is_empty() {
        state = state.set(cx, "case_values", vector_of(cx, rw.body.type_of(flag), cases));
    }
    rw.replace_with(op, state);
    Some(())
}

/// Leaves out the cases that the test refuses, if there are any.
fn keep_cases(rw: &mut Rewriter<'_>, op: OpId, keep: impl Fn(Attr, &Jump) -> bool) -> Option<()> {
    let mut all = cases(rw, op)?;
    let before = all.len();
    all.retain(|(value, to)| keep(*value, to));
    let default = jump(rw.cx, rw.op(op), 0);
    (all.len() < before).then(|| new_switch(rw, op, &default, &all))?
}

/// Goes where a switch goes if its flag has this value.
fn take_case(rw: &mut Rewriter<'_>, op: OpId, value: Attr) -> Option<()> {
    let number = cases(rw, op)?.iter().position(|(case, _)| *case == value);
    branch_as(rw, op, number.map_or(0, |at| at + 1))
}

fn collapse_cases(rw: &mut Rewriter<'_>, op: OpId) -> Option<()> {
    let mut all = cases(rw, op)?;
    let mut default = jump(rw.cx, rw.op(op), 0);
    let mut changed = false;
    for to in all.iter_mut().map(|(_, to)| to).chain([&mut default]) {
        if let Some(new) = collapse(rw, to) {
            *to = new;
            changed = true;
        }
    }
    changed.then(|| new_switch(rw, op, &default, &all))?
}

/// The switch before this one, if it has the same flag and only it leads here.
fn switch_before(rw: &Rewriter<'_>, op: OpId) -> Option<OpId> {
    let before = only_jump_to(rw.body, rw.body.block_of(op)?)?;
    let flag = SwitchOp::view(rw.cx, rw.op(before))?.flag();
    (flag == rw.body.operand(op, 0)).then_some(before)
}

/// The value of the flag is known after a case of another switch.
fn same_switch_again(rw: &mut Rewriter<'_>, op: OpId) -> Option<()> {
    let before = switch_before(rw, op)?;
    let here = rw.body.block_of(op)?;
    let (value, _) = cases(rw, before)?.into_iter().find(|(_, to)| to.to == here)?;
    take_case(rw, op, value)
}

/// After the default of another switch, the flag has none of the values that lead elsewhere.
fn switch_after_default(rw: &mut Rewriter<'_>, op: OpId) -> Option<()> {
    let before = switch_before(rw, op)?;
    let here = rw.body.block_of(op)?;
    if rw.op(before).successors()[0] != here {
        return None;
    }
    let gone: Vec<_> = cases(rw, before)?.into_iter().map(|(value, _)| value).collect();
    keep_cases(rw, op, |value, _| !gone.contains(&value))
}
