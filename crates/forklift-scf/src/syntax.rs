//! The syntaxes of `scf` that aren't formats.

use forklift_ir::body::{OpRef, RegionId, ValueId};
use forklift_ir::data::{Attr, DYNAMIC, Type, TypeData};
use forklift_ir::declare::format::Element;
use forklift_ir::dialect::{Directive, OwnSyntax};
use forklift_ir::location::Checked;
use forklift_ir::text::{
    Argument, Assignments, Brackets, FormatState, IndexList, OpReader, ParsedOp, Printer,
};

use crate::{ExecuteRegionOp, ForOp, ForallOp, ParallelOp};

/// The operations with a syntax of their own: how it is read, and how it is written.
pub const OWN: [OwnSyntax; 7] = [
    ("execute_region", read_execute_region, write_execute_region),
    ("for", read_for, write_for),
    ("forall", read_forall, write_forall),
    ("forall.in_parallel", read_in_parallel, write_in_parallel),
    ("if", read_if, write_if),
    ("parallel", read_parallel, write_parallel),
    ("while", read_while, write_while),
];

/// `case 1 {...} case 2 {...}`, where the regions are the last ones that the operation has.
pub const SWITCH_CASES: Directive = Directive {
    name: "SwitchCases",
    is_next: None,
    read: Some(read_cases),
    print: Some(write_cases),
    read_params: None,
    print_params: None,
};

/// Reads `-> i32` or `-> (i32, f32)`, if it is there.
fn optional_results(r: &mut OpReader<'_>, op: &mut ParsedOp) -> Checked {
    if r.text.accept("->") {
        op.results.extend(r.text.function_results()?);
    }
    Ok(())
}

/// Reads a region, whose last operation can be left out.
fn region_with_end<'a>(
    r: &mut OpReader<'a>,
    args: &[Argument<'a>],
    end: &str,
) -> Checked<RegionId> {
    let region = r.region_with(args, false)?;
    r.ensure_end(region, end);
    Ok(region)
}

fn give_types(args: &mut [Argument<'_>], types: &[Type]) {
    for (arg, &ty) in args.iter_mut().zip(types) {
        arg.ty = ty;
    }
}

/// Reads `-> i32 no_inline {...}`.
fn read_execute_region(r: &mut OpReader<'_>, op: &mut ParsedOp) -> Checked {
    optional_results(r, op)?;
    if r.text.accept("no_inline") {
        op.attrs.push((r.text.context().str("no_inline"), Attr::UNIT));
    }
    op.regions.push(r.region(false)?);
    r.optional_dict(false, op)
}

fn write_execute_region<'a>(p: &mut Printer<'a>, op: OpRef<'a>) {
    let cx = p.context();
    let op = ExecuteRegionOp(op);
    p.optional_results(op.0.result_types());
    p.text(if op.no_inline(cx) { " no_inline " } else { " " });
    p.region(op.region(), false, true, false);
    p.optional_dict(&op.0.all_attrs(cx), false, &["no_inline"]);
}

/// Reads `unsigned %i = %from to %to step %step iter_args(%a = %b) -> (f32) : i32 {...}`.
fn read_for(r: &mut OpReader<'_>, op: &mut ParsedOp) -> Checked {
    if r.text.accept("unsigned") {
        op.attrs.push((r.text.context().str("unsignedCmp"), Attr::UNIT));
    }
    let counter = r.operand()?;
    let mut bounds = Vec::new();
    for word in ["=", "to", "step"] {
        r.text.literal(word)?;
        bounds.push(r.operand()?);
    }
    let mut carried = Assignments::default();
    if r.text.accept("iter_args") {
        carried = r.assignments()?;
        r.text.literal("->")?;
        op.results.extend(r.text.function_results()?);
    }
    if carried.args.len() != op.results.len() {
        let message = "mismatch in number of loop-carried values and defined values";
        return Err(r.refuse_op(message));
    }
    let ty = if r.text.accept(":") { r.text.ty()? } else { Type::INDEX };
    give_types(&mut carried.args, &op.results);
    carried.args.insert(0, Argument::new(counter, ty, None));
    // The operands come after the region, so that they can't be something from inside.
    op.regions.push(region_with_end(r, &carried.args, "scf.yield")?);
    r.resolve_each(&bounds, ty, op)?;
    let types = op.results.to_vec();
    r.resolve_all(&carried.values, &types, r.op_loc(), op)?;
    r.optional_dict(false, op)
}

fn write_for<'a>(p: &mut Printer<'a>, op: OpRef<'a>) {
    let (cx, op) = (p.context(), ForOp(op));
    let (args, inits) = (op.0.entry_args(0), op.init_args());
    p.text(if op.unsigned_cmp(cx) { " unsigned " } else { " " });
    p.value(args[0]);
    for (before, value) in
        [(" = ", op.lower_bound()), (" to ", op.upper_bound()), (" step ", op.step())]
    {
        p.text(before);
        p.value(value);
    }
    let has_inits = inits.len() > 0;
    p.assignments(" iter_args", &args[1..], inits);
    if has_inits {
        p.text(" -> (");
        p.types(op.0.operand_types().skip(3));
        p.text(")");
    }
    p.text(" ");
    let ty = op.0.body.type_of(args[0]);
    if ty != Type::INDEX {
        p.text(" : ");
        p.ty(ty);
        p.text(" ");
    }
    p.region(op.region(), false, has_inits, false);
    p.optional_dict(&op.0.all_attrs(cx), false, &["unsignedCmp"]);
}

/// Reads `(8, %n)` after a word, and finds the values in it.
fn index_operands<'a>(
    r: &mut OpReader<'a>,
    word: &str,
    op: &mut ParsedOp,
) -> Checked<IndexList<'a>> {
    r.text.literal(word)?;
    let list = r.index_list(Brackets::Round)?;
    r.resolve_each(&list.values, Type::INDEX, op)?;
    Ok(list)
}

/// Reads `in (8, %n)`, or `= (0, 0) to (8, %n) step (1, 1)`.
fn read_ranges<'a>(
    r: &mut OpReader<'a>,
    rank: usize,
    op: &mut ParsedOp,
) -> Checked<[IndexList<'a>; 3]> {
    let all = |number| IndexList { numbers: vec![number; rank], values: Vec::new() };
    if r.text.sees("in") {
        return Ok([all(0), index_operands(r, "in", op)?, all(1)]);
    }
    let from = index_operands(r, "=", op)?;
    let to = index_operands(r, "to", op)?;
    Ok([from, to, index_operands(r, "step", op)?])
}

/// Reads `(%i, %j) in (8, %n) shared_outs(%a = %b) -> (tensor<8xf32>) {...}`.
fn read_forall(r: &mut OpReader<'_>, op: &mut ParsedOp) -> Checked {
    let cx = r.text.context();
    let mut args = r.arguments()?;
    let ranges = read_ranges(r, args.len(), op)?;
    let mut shared = Assignments::default();
    let at = r.text.loc_at(r.text.place());
    if r.text.accept("shared_outs") {
        shared = r.assignments()?;
        optional_results(r, op)?;
        let types = op.results.to_vec();
        r.resolve_all(&shared.values, &types, at, op)?;
    }
    args.iter_mut().for_each(|arg| arg.ty = Type::INDEX);
    give_types(&mut shared.args, &op.results);
    args.extend(shared.args);
    op.regions.push(region_with_end(r, &args, "scf.forall.in_parallel")?);
    r.optional_dict(false, op)?;
    let names = ["staticLowerBound", "staticUpperBound", "staticStep"];
    for (name, list) in names.into_iter().zip(&ranges) {
        op.attrs.push((cx.str(name), cx.i64_array(&list.numbers)));
    }
    let sizes = ranges.iter().map(|list| list.values.len()).chain([shared.values.len()]);
    op.attrs.push((cx.str("operandSegmentSizes"), segments(r, sizes)));
    Ok(())
}

/// The attribute that says how many operands each name stands for.
fn segments(r: &OpReader<'_>, sizes: impl Iterator<Item = usize>) -> Attr {
    let sizes: Vec<_> = sizes.map(|size| i32::try_from(size).unwrap_or(i32::MAX)).collect();
    r.text.context().i32_array(&sizes)
}

fn write_forall<'a>(p: &mut Printer<'a>, op: OpRef<'a>) {
    let (cx, op) = (p.context(), ForallOp(op));
    let (from, to, step) =
        (op.static_lower_bound(cx), op.static_upper_bound(cx), op.static_step(cx));
    let (counters, shared) = op.0.entry_args(0).split_at(to.len());
    p.text(" (");
    p.values(counters.iter().copied());
    if are_all(p, op.0, &from, op.dynamic_lower_bound(cx), 0)
        && are_all(p, op.0, &step, op.dynamic_step(cx), 1)
    {
        p.text(") in ");
        p.index_list(Brackets::Round, &to, op.dynamic_upper_bound(cx));
    } else {
        p.text(") = ");
        p.index_list(Brackets::Round, &from, op.dynamic_lower_bound(cx));
        p.text(" to ");
        p.index_list(Brackets::Round, &to, op.dynamic_upper_bound(cx));
        p.text(" step ");
        p.index_list(Brackets::Round, &step, op.dynamic_step(cx));
    }
    p.assignments(" shared_outs", shared, op.outputs(cx));
    p.text(" ");
    if !shared.is_empty() {
        p.text("-> (");
        p.types(op.0.result_types());
        p.text(") ");
    }
    p.region(op.region(), false, op.0.results().len() > 0, false);
    let hidden = ["operandSegmentSizes", "staticLowerBound", "staticUpperBound", "staticStep"];
    p.optional_dict(&op.0.all_attrs(cx), false, &hidden);
}

/// Whether each number is known to be this one, be it given as a number or as a constant value.
fn are_all(
    p: &Printer<'_>,
    op: OpRef<'_>,
    numbers: &[i64],
    mut values: impl Iterator<Item = ValueId>,
    wanted: i64,
) -> bool {
    let cx = p.context();
    let mut known = || cx.as_i64(op.body.constant(cx, values.next()?)?);
    numbers.iter().all(|&number| {
        let number = if number == DYNAMIC { known() } else { Some(number) };
        number == Some(wanted)
    })
}

/// Reads `{...}`, whose block can be empty.
fn read_in_parallel(r: &mut OpReader<'_>, op: &mut ParsedOp) -> Checked {
    let region = r.region(false)?;
    if r.body().entry(region).is_none() {
        r.body().append_block(region);
    }
    op.regions.push(region);
    r.optional_dict(false, op)
}

fn write_in_parallel<'a>(p: &mut Printer<'a>, op: OpRef<'a>) {
    p.text(" ");
    p.region(op.regions()[0], false, false, false);
    p.optional_dict(&op.all_attrs(p.context()), false, &[]);
}

/// Reads `%condition -> f32 {...} else {...}`.
fn read_if(r: &mut OpReader<'_>, op: &mut ParsedOp) -> Checked {
    let condition = r.operand()?;
    op.operands.push(r.resolve(condition, Type::I1)?);
    optional_results(r, op)?;
    op.regions.push(region_with_end(r, &[], "scf.yield")?);
    let other = if r.text.accept("else") {
        region_with_end(r, &[], "scf.yield")?
    } else {
        r.body().new_region()
    };
    op.regions.push(other);
    r.optional_dict(false, op)
}

fn write_if<'a>(p: &mut Printer<'a>, op: OpRef<'a>) {
    let has_results = op.results().len() > 0;
    p.text(" ");
    p.values(op.operands());
    if has_results {
        p.text(" -> (");
        p.types(op.result_types());
        p.text(")");
    }
    p.text(" ");
    p.region(op.regions()[0], false, has_results, false);
    if op.body.entry(op.regions()[1]).is_some() {
        p.text(" else ");
        p.region(op.regions()[1], false, has_results, false);
    }
    p.optional_dict(&op.all_attrs(p.context()), false, &[]);
}

/// Reads `(%i) = (%from) to (%to) step (%step) init (%a) -> f32 {...}`.
fn read_parallel(r: &mut OpReader<'_>, op: &mut ParsedOp) -> Checked {
    let mut args = r.arguments()?;
    let count = args.len();
    for word in ["=", "to", "step"] {
        r.text.literal(word)?;
        let bounds = r.operands_in(Some(count))?;
        r.resolve_each(&bounds, Type::INDEX, op)?;
    }
    let inits = if r.text.accept("init") { r.operands_in(None)? } else { Vec::new() };
    optional_results(r, op)?;
    args.iter_mut().for_each(|arg| arg.ty = Type::INDEX);
    let body = r.region_with(&args, false)?;
    op.regions.push(body);
    let sizes = segments(r, [count, count, count, inits.len()].into_iter());
    op.attrs.push((r.text.context().str("operandSegmentSizes"), sizes));
    r.optional_dict(false, op)?;
    let types = op.results.to_vec();
    r.resolve_all(&inits, &types, r.op_loc(), op)?;
    r.ensure_end(body, "scf.reduce");
    Ok(())
}

fn write_parallel<'a>(p: &mut Printer<'a>, op: OpRef<'a>) {
    let (cx, op) = (p.context(), ParallelOp(op));
    p.text(" (");
    p.values(op.0.entry_args(0).iter().copied());
    p.text(") = (");
    p.values(op.lower_bound(cx));
    p.text(") to (");
    p.values(op.upper_bound(cx));
    p.text(") step (");
    p.values(op.step(cx));
    p.text(")");
    if op.init_vals(cx).len() > 0 {
        p.text(" init (");
        p.values(op.init_vals(cx));
        p.text(")");
    }
    p.optional_results(op.0.result_types());
    p.text(" ");
    p.region(op.region(), false, true, false);
    p.optional_dict(&op.0.all_attrs(cx), false, &["operandSegmentSizes"]);
}

/// Reads `(%a = %b) : (f32) -> f32 {...} do {...}`.
fn read_while(r: &mut OpReader<'_>, op: &mut ParsedOp) -> Checked {
    let cx = r.text.context();
    let mut carried = r.optional_assignments()?.unwrap_or_default();
    let at = r.text.place();
    r.text.literal(":")?;
    let ty = r.text.ty()?;
    let TypeData::Function { inputs, results } = cx.type_data(ty) else {
        let found = cx.quoted(ty);
        let message =
            format!("invalid kind of type specified: expected builtin.function, but found {found}");
        return r.text.refuse_at(at, message);
    };
    op.results.extend(results.iter().copied());
    let (wanted, got) = (carried.values.len(), inputs.len());
    if wanted != got {
        let message =
            format!("expected as many input types as operands (expected {wanted} got {got})");
        return r.text.refuse_at(at, message);
    }
    r.resolve_all(&carried.values, inputs, r.op_loc(), op)?;
    give_types(&mut carried.args, inputs);
    op.regions.push(r.region_with(&carried.args, false)?);
    r.text.literal("do")?;
    op.regions.push(r.region(false)?);
    r.optional_dict(true, op)
}

fn write_while<'a>(p: &mut Printer<'a>, op: OpRef<'a>) {
    p.assignments(" ", op.entry_args(0), op.operands());
    p.text(" : ");
    p.function_type(op.operand_types(), op.result_types());
    p.text(" ");
    p.region(op.regions()[0], false, true, false);
    p.text(" do ");
    p.region(op.regions()[1], true, true, false);
    p.optional_dict(&op.all_attrs(p.context()), true, &[]);
}

fn read_cases<'a>(
    r: &mut OpReader<'a>,
    _: &[Element],
    state: &mut FormatState<'a>,
    op: &mut ParsedOp,
) -> Checked {
    let cx = r.text.context();
    let (mut cases, mut regions) = (Vec::new(), Vec::new());
    while r.text.accept("case") {
        cases.push(r.text.integer()?);
        regions.push(r.region(false)?);
    }
    state.regions.last_mut().expect("the declaration names the regions").extend(regions);
    op.attrs.push((cx.str("cases"), cx.i64_array(&cases)));
    Ok(())
}

fn write_cases<'a>(p: &mut Printer<'a>, _: &[Element], op: OpRef<'a>) {
    let cases = op.ints(p.context(), "cases");
    let regions = &op.regions()[op.regions().len().saturating_sub(cases.len())..];
    for (case, &region) in cases.iter().zip(regions) {
        p.line_inside();
        p.text(&format!("case {case} "));
        p.region(region, false, true, false);
    }
}
