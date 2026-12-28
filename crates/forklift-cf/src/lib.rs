//! The `cf` dialect: jumps between blocks.
//!
//! What a declaration can't hold follows `mlir/lib/Dialect/ControlFlow/IR/ControlFlowOps.cpp` of
//! LLVM 23.1.4.

use std::sync::Arc;

use forklift_ir::Context;
use forklift_ir::body::OpRef;
use forklift_ir::data::{Attr, TypeData};
use forklift_ir::declare::format::Element;
use forklift_ir::declare::load;
use forklift_ir::dialect::{Dialect, Directive};
use forklift_ir::int::Int;
use forklift_ir::interfaces::Passed;
use forklift_ir::location::Checked;
use forklift_ir::text::{FormatState, OpReader, ParsedOp, Printer};

/// The dialect.
///
/// # Panics
/// Never: the declarations are part of the program, and tests read them.
#[must_use]
pub fn dialect() -> Dialect {
    let mut dialect = load(include_str!("cf.toml")).expect("right declarations");
    dialect.op_mut("br").interfaces.branch = Some(|_, op, _| (0..op.operands().len()).into());
    dialect.op_mut("cond_br").interfaces.branch = Some(|cx, op, number| {
        op.operand_range(cx, ["trueDestOperands", "falseDestOperands"][number]).into()
    });
    let switch = dialect.op_mut("switch");
    switch.verify = Some(Arc::new(verify_switch));
    switch.interfaces.branch = Some(passed_by_switch);
    dialect.directives.push(Directive {
        name: "SwitchOpCases",
        read: Some(read_cases),
        print: Some(print_cases),
        ..Directive::default()
    });
    dialect
}

/// The places of the parts of `cf.switch` in its declaration.
mod switch {
    pub const FLAG: usize = 0;
    pub const DEFAULT: usize = 1;
    pub const CASES: usize = 2;
    pub const DEFAULT_BLOCK: usize = 0;
    pub const CASE_BLOCKS: usize = 1;
}

/// Reads `default: ^bb1(%a : i32), 42: ^bb2`.
fn read_cases<'a>(
    r: &mut OpReader<'a>,
    _: &[Element],
    state: &mut FormatState<'a>,
    op: &mut ParsedOp,
) -> Checked {
    let cx = r.text.context();
    r.text.literal("default")?;
    read_jump(r, state, switch::DEFAULT_BLOCK, switch::DEFAULT)?;
    let element = state.operand_types[switch::FLAG][0];
    let TypeData::Integer { width, .. } = *cx.type_data(element) else {
        return r.text.refuse("invalid kind of type specified");
    };
    let mut values = Vec::new();
    while r.text.accept(",") {
        let value = if r.text.accept("true") { 1 } else { r.text.integer()? };
        values.extend(Int::new(width, value).to_bytes());
        read_jump(r, state, switch::CASE_BLOCKS, switch::CASES)?;
    }
    let count = state.successors[switch::CASE_BLOCKS].len();
    if count > 0 {
        let shape = Box::new([i64::try_from(count).unwrap_or(i64::MAX)]);
        let ty = cx.ty(TypeData::Vector { shape, scalable: Box::new([false]), element });
        op.attrs.push((cx.str("case_values"), cx.dense(ty, values)));
    }
    Ok(())
}

/// Reads `: ^bb1(%a : i32)` after the value of a case.
fn read_jump<'a>(
    r: &mut OpReader<'a>,
    state: &mut FormatState<'a>,
    blocks: usize,
    passed: usize,
) -> Checked {
    r.text.literal(":")?;
    let (block, operands, types) = r.jump()?;
    state.successors[blocks].push(block);
    state.group_sizes[passed].push(i32::try_from(operands.len()).unwrap_or(i32::MAX));
    state.operands[passed].extend(operands);
    state.operand_types[passed].extend(types);
    Ok(())
}

fn print_cases<'a>(p: &mut Printer<'a>, _: &[Element], op: OpRef<'a>) {
    let cx = p.context();
    let jump = |p: &mut Printer<'a>, number: usize| {
        let passed = passed_by_switch(cx, op, number);
        p.jump(op.successors()[number], &op.operands_in(passed.operands).collect::<Vec<_>>());
    };
    p.text("  default: ");
    jump(p, 0);
    let Some(values) = case_values(cx, op) else { return };
    for (number, value) in values.iter().enumerate() {
        p.text(",");
        p.line_inside();
        let value = cx.as_int(*value).and_then(Int::as_u64).unwrap_or(u64::MAX);
        p.text(&format!("  {value}: "));
        jump(p, number + 1);
    }
    p.line_inside();
}

/// The value of each case, in the order of the blocks to jump to.
#[must_use]
pub fn case_values(cx: &Context, switch: OpRef<'_>) -> Option<Vec<Attr>> {
    let values = cx.elements(switch.attr(cx, "case_values")?)?;
    let cases = 0..switch.successors().len().saturating_sub(1);
    cases.map(|at| values.get(at).or(values.first()).copied()).collect()
}

fn passed_by_switch(cx: &Context, op: OpRef<'_>, number: usize) -> Passed {
    if number == 0 {
        return op.operand_range(cx, "defaultOperands").into();
    }
    let sizes = op.attr(cx, "case_operand_segments").and_then(|sizes| cx.as_ints(sizes));
    let sizes: Vec<_> = sizes.iter().flatten().map(|&n| usize::try_from(n).unwrap_or(0)).collect();
    let start =
        op.operand_range(cx, "caseOperands").start + sizes.iter().take(number - 1).sum::<usize>();
    (start..start + sizes.get(number - 1).copied().unwrap_or(0)).into()
}

fn verify_switch(cx: &Context, op: OpRef<'_>) -> Checked {
    let blocks = op.successors().len() - 1;
    let values = op.attr(cx, "case_values");
    if values.is_none() && blocks == 0 {
        return Ok(());
    }
    let flag = op.operand_types().next();
    let ty = values.and_then(|values| cx.attr_type(values)).and_then(|ty| cx.element_type(ty));
    if let (Some(flag), Some(ty)) = (flag, ty)
        && flag != ty
    {
        let (flag, ty) = (cx.quoted(flag), cx.quoted(ty));
        let message = format!("'flag' type ({flag}) should match case value type ({ty})");
        return Err(op.op_error(cx, &message));
    }
    let shape = values.and_then(|values| cx.shape(cx.attr_type(values)?));
    let count = shape.map_or(0, |shape| shape.iter().fold(1_i64, |all, &n| all.saturating_mul(n)));
    if usize::try_from(count) != Ok(blocks) {
        let message = format!(
            "number of case values ({count}) should match number of case destinations ({blocks})"
        );
        return Err(op.op_error(cx, &message));
    }
    Ok(())
}
