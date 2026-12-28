//! The syntaxes of operations that aren't formats.

use forklift_ir::body::{OpRef, OpState, Place, RegionId};
use forklift_ir::data::{OpName, Type, TypeData};
use forklift_ir::dialect::OwnSyntax;
use forklift_ir::location::{Checked, Loc};
use forklift_ir::text::{Argument, OpReader, ParsedOp, Printer};

/// More results than this can't get names from the text.
const MOST_NAMES: usize = 1 << 16;

/// The operations with a syntax of their own: how it is read, and how it is written.
pub const OWN: [OwnSyntax; 8] = [
    ("isolated_region", read_isolated, write_isolated),
    ("polyfor", read_polyfor, write_polyfor),
    ("pretty_printed_region", read_pretty, write_pretty),
    ("region_if", read_if, write_if),
    ("single_no_terminator_custom_asm_op", read_region, |p, op| {
        p.region(op.regions()[0], false, false, false);
    }),
    ("string_attr_pretty_name", read_names, write_names),
    ("with_bounds_region", read_bounds, write_bounds),
    ("wrapping_region", read_wrapping, write_wrapping),
];

fn read_region(r: &mut OpReader<'_>, op: &mut ParsedOp) -> Checked {
    op.regions.push(r.region(false)?);
    Ok(())
}

/// Reads `%x {...}`, where the argument inside has the operand's name.
fn read_isolated(r: &mut OpReader<'_>, op: &mut ParsedOp) -> Checked {
    let operand = r.operand()?;
    op.operands.push(r.resolve(operand, Type::INDEX)?);
    op.regions.push(r.region_with(&[Argument::new(operand, Type::INDEX, None)], true)?);
    Ok(())
}

fn write_isolated<'a>(p: &mut Printer<'a>, op: OpRef<'a>) {
    p.text(" ");
    p.values(op.operands());
    p.shadow(op.entry_args(0), op.operands());
    p.text(" ");
    p.region(op.regions()[0], false, true, false);
}

/// Reads `%i, %j {...}`.
fn read_polyfor(r: &mut OpReader<'_>, op: &mut ParsedOp) -> Checked {
    let mut args = Vec::new();
    while r.sees_value() {
        let mut arg = r.argument(false)?;
        arg.ty = Type::INDEX;
        args.push(arg);
        if !r.text.accept(",") {
            break;
        }
    }
    op.regions.push(r.region_with(&args, false)?);
    Ok(())
}

fn write_polyfor<'a>(p: &mut Printer<'a>, op: OpRef<'a>) {
    p.text(" ");
    p.values(op.entry_args(0).iter().copied());
    p.text(" ");
    p.region(op.regions()[0], false, true, false);
}

/// Reads operands, and then the rest of the generic form or `start x.op end : (i32, i32) -> i32`.
fn read_pretty(r: &mut OpReader<'_>, op: &mut ParsedOp) -> Checked {
    let (cx, start) = (r.text.context(), r.text.loc_at(r.text.place()));
    let operands = r.operands()?;
    if !r.text.accept("start") {
        return r.generic_from_here(&operands, op);
    }
    let inner = r.op_name()?;
    r.text.literal("end")?;
    r.text.literal(":")?;
    let type_at = r.text.place();
    let ty = r.text.ty()?;
    let TypeData::Function { inputs, results } = cx.type_data(ty) else {
        return r.text.refuse_at(type_at, "expected a function type");
    };
    let Some(&first) = inputs.first() else {
        return r.text.refuse_at(type_at, "expected a function type with inputs");
    };
    let loc = r.trailing_loc()?.unwrap_or(start);
    r.resolve_all(&operands, inputs, start, op)?;
    op.regions.push(region_of_one(r, inner, first, loc));
    op.results.extend(results.iter().copied());
    op.loc = Some(loc);
    Ok(())
}

/// Makes a region where an operation takes two values and gives one, all of one type.
fn region_of_one(r: &mut OpReader<'_>, name: OpName, ty: Type, loc: Loc) -> RegionId {
    let end = r.text.context().name("test.return");
    let body = r.body();
    let region = body.new_region();
    let block = body.append_block(region);
    let args = [body.add_arg(block, ty, loc), body.add_arg(block, ty, loc)];
    let op = body.insert(OpState::new(name, loc).operands(&args).results(&[ty]), Place::End(block));
    let given = body.result(op, 0);
    body.insert(OpState::new(end, loc).operands(&[given]), Place::End(block));
    region
}

fn write_pretty<'a>(p: &mut Printer<'a>, op: OpRef<'a>) {
    p.text(" ");
    p.values(op.operands());
    if first_inside(op).is_some_and(|op| p.context().op_name(op.name()) == "test.special.op") {
        p.text(" start test.special.op end");
    } else {
        p.text(" (");
        p.region(op.regions()[0], true, true, false);
        p.text(")");
    }
    p.text(" : ");
    p.function_type(op.operand_types(), op.result_types());
}

fn first_inside(op: OpRef<'_>) -> Option<OpRef<'_>> {
    let block = op.body.entry(*op.regions().first()?)?;
    Some(op.body.op(op.body.first_op(block)?))
}

const PARTS: [&str; 3] = ["then", "else", "join"];

/// Reads `%a: i32 -> i32 then {...} else {...} join {...}`.
fn read_if(r: &mut OpReader<'_>, op: &mut ParsedOp) -> Checked {
    let operands = r.operands()?;
    r.text.literal(":")?;
    let types = r.text.types()?;
    r.text.literal("->")?;
    op.results.extend(r.text.function_results()?);
    for word in PARTS {
        r.text.literal(word)?;
        op.regions.push(r.region(false)?);
    }
    let end = r.text.loc_at(r.text.place());
    r.resolve_all(&operands, &types, end, op)
}

fn write_if<'a>(p: &mut Printer<'a>, op: OpRef<'a>) {
    p.text(" ");
    p.values(op.operands());
    p.text(": ");
    p.types(op.operand_types());
    if op.results().len() == 0 {
        p.text(" -> ()");
    }
    p.optional_results(op.result_types());
    for (word, &region) in PARTS.iter().zip(op.regions()) {
        p.text(&format!(" {word} "));
        p.region(region, true, true, false);
    }
}

/// Reads nothing but attributes. The names before the operation say how many results it has, and
/// are kept unless the attributes give others.
fn read_names(r: &mut OpReader<'_>, op: &mut ParsedOp) -> Checked {
    let cx = r.text.context();
    let begins_right = |name: &&str| !name.starts_with(|c: char| c.is_ascii_digit());
    let names = r.result_names().take(MOST_NAMES + 1);
    let names: Vec<_> =
        names.map(|name| cx.string(Some(name).filter(begins_right).unwrap_or(""))).collect();
    if names.len() > MOST_NAMES {
        return Err(r.refuse_op("has too many results"));
    }
    op.results.extend(names.iter().map(|_| Type::I32));
    r.optional_dict(true, op)?;
    if op.attr(cx, "names").is_none() && !names.is_empty() {
        op.attrs.push((cx.str("names"), cx.array(&names)));
    }
    Ok(())
}

fn write_names<'a>(p: &mut Printer<'a>, op: OpRef<'a>) {
    let cx = p.context();
    let names = op.attr(cx, "names").and_then(|names| cx.as_array(names)).unwrap_or(&[]);
    let agree = names.len() == op.results().len()
        && op.results().zip(names).all(|(value, &name)| {
            let written = p.text_of(|p| p.value(value));
            cx.as_str(name).is_some_and(|name| written.get(1..) == Some(name))
        });
    p.optional_dict(&op.all_attrs(cx), true, if agree { &["names"] } else { &[] });
}

/// Reads `{...} %arg: i32 {...}`.
fn read_bounds(r: &mut OpReader<'_>, op: &mut ParsedOp) -> Checked {
    r.optional_dict(false, op)?;
    let arg = r.argument(true)?;
    op.regions.push(r.region_with(&[arg], false)?);
    Ok(())
}

fn write_bounds<'a>(p: &mut Printer<'a>, op: OpRef<'a>) {
    p.optional_dict(&op.all_attrs(p.context()), false, &[]);
    p.text(" ");
    if let Some(&arg) = op.entry_args(0).first() {
        p.argument(arg, &[]);
    }
    p.text(" ");
    p.region(op.regions()[0], false, true, false);
}

/// Reads `wraps "x.op"() : () -> ()`. The results and the location are those of the operation inside.
fn read_wrapping(r: &mut OpReader<'_>, op: &mut ParsedOp) -> Checked {
    r.text.literal("wraps")?;
    let name = r.text.context().name("test.return");
    let region = r.body().new_region();
    let block = r.body().append_block(region);
    let inner = r.generic_op_in(block)?;
    let body = r.body();
    let (loc, values) = (body.loc(inner), body.results(inner).collect::<Vec<_>>());
    body.insert(OpState::new(name, loc).operands(&values), Place::End(block));
    op.results.extend(values.iter().map(|&value| body.type_of(value)));
    op.regions.push(region);
    op.loc = Some(loc);
    Ok(())
}

fn write_wrapping<'a>(p: &mut Printer<'a>, op: OpRef<'a>) {
    p.text(" wraps ");
    if let Some(inner) = first_inside(op) {
        p.quoted(p.context().op_name(inner.name()));
        p.generic_op(inner);
    }
}
