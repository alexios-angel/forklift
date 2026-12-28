//! Checks of `scf` operations that a declaration can't express.

use forklift_ir::Context;
use forklift_ir::body::OpRef;
use forklift_ir::data::{Attr, Type};
use forklift_ir::dialect::OwnCheck;
use forklift_ir::interfaces::check_index_list;
use forklift_ir::location::Checked;

use crate::flow::{end, entry_args, rank};
use crate::{ForallOp, ParallelOp, YieldOp};

/// Checks that come before those of the operations inside.
pub const BEFORE_REGIONS: [OwnCheck; 9] = [
    ("execute_region", execute_region),
    ("for", for_loop),
    ("forall", forall),
    ("forall.in_parallel", in_parallel),
    ("if", if_then_else),
    ("index_switch", index_switch),
    ("parallel", parallel),
    ("reduce.return", reduce_return),
    ("while", while_loop),
];

/// Checks that come after them.
pub const AFTER_REGIONS: [OwnCheck; 2] = [("for", for_body), ("reduce", reduce)];

/// An error about an operation, unless all is right.
fn problem(cx: &Context, op: OpRef<'_>, message: Option<String>) -> Checked {
    message.map_or(Ok(()), |message| Err(op.op_error(cx, &message)))
}

/// The types of the arguments of the first block of a region.
fn arg_types<'a>(op: OpRef<'a>, region: usize) -> impl ExactSizeIterator<Item = Type> + Clone + 'a {
    entry_args(op, region).iter().map(move |&arg| op.body.type_of(arg))
}

fn execute_region(cx: &Context, op: OpRef<'_>) -> Checked {
    let message = if op.body.entry(op.regions()[0]).is_none() {
        "region needs to have at least one block"
    } else if !entry_args(op, 0).is_empty() {
        "region cannot have any arguments"
    } else {
        return Ok(());
    };
    Err(op.op_error(cx, message))
}

fn for_loop(cx: &Context, op: OpRef<'_>) -> Checked {
    let message = if entry_args(op, 0).is_empty() {
        "expected body to have at least 1 argument(s) for the induction variable, but got 0"
    } else if op.operands().len() - 3 != op.results().len() {
        "mismatch in number of loop-carried values and defined values"
    } else {
        return Ok(());
    };
    Err(op.op_error(cx, message))
}

fn for_body(cx: &Context, op: OpRef<'_>) -> Checked {
    let (mut args, results) = (arg_types(op, 0), op.result_types());
    if args.next() != op.operand_types().next() {
        let message = "expected induction variable to be same type as bounds and step";
        return Err(op.op_error(cx, message));
    }
    if args.len() != results.len() {
        let message = "mismatch in number of basic block args and defined values";
        return Err(op.op_error(cx, message));
    }
    let inits = op.operand_types().skip(3);
    for (at, ((init, arg), result)) in inits.zip(args).zip(results).enumerate() {
        let what = if init != result {
            "operand"
        } else if arg != result {
            "region arg"
        } else {
            continue;
        };
        let message = format!("types mismatch between {at}th iter {what} and defined value");
        return Err(op.op_error(cx, &message));
    }
    Ok(())
}

fn forall(cx: &Context, op: OpRef<'_>) -> Checked {
    let loops = rank(cx, op);
    problem(cx, op, wrong_values(cx, op, loops))?;
    let mapping = ForallOp(op).mapping(cx);
    problem(cx, op, mapping.and_then(|mapping| wrong_mapping(cx, mapping, loops)))?;
    for (what, name, of) in [
        ("lower bound", "staticLowerBound", "dynamicLowerBound"),
        ("upper bound", "staticUpperBound", "dynamicUpperBound"),
        ("step", "staticStep", "dynamicStep"),
    ] {
        let given = op.operand_range(cx, of).len();
        check_index_list(cx, op, what, loops, &op.ints(cx, name), given)?;
    }
    Ok(())
}

/// Says what is wrong with the results and the arguments of a `scf.forall`.
fn wrong_values(cx: &Context, op: OpRef<'_>, loops: usize) -> Option<String> {
    let args = arg_types(op, 0);
    let (results, outputs) = (op.results().len(), op.operand_range(cx, "outputs"));
    if results != outputs.len() {
        return Some(format!("produces {results} results, but has only {} outputs", outputs.len()));
    }
    if args.len() != loops + outputs.len() {
        return Some(format!("region expects {loops} arguments"));
    }
    if let Some(at) = args.clone().take(loops).position(|ty| ty != Type::INDEX) {
        return Some(format!("expects {at}-th block argument to be an index"));
    }
    let mut pairs = args.skip(loops).zip(op.operand_types().skip(outputs.start));
    let at = pairs.position(|(arg, output)| arg != output)?;
    Some(format!("type mismatch between {at}-th output and corresponding block argument"))
}

/// Says what is wrong with the devices that the threads are for: there has to be one for each
/// number, and perhaps one more that masks them. Which one that is can't be told here, because
/// these attributes belong to dialects for graphics cards.
fn wrong_mapping(cx: &Context, mapping: Attr, loops: usize) -> Option<String> {
    let devices = cx.as_array(mapping).filter(|devices| !devices.is_empty())?;
    let fits = (loops..=loops + 1).contains(&devices.len());
    (!fits).then(|| "mapping attribute size must match op rank".to_owned())
}

/// What stands in it has to put the results of the threads together, as
/// `tensor.parallel_insert_slice` does. An operation that isn't known may do so.
fn in_parallel(cx: &Context, op: OpRef<'_>) -> Checked {
    let combines = |inner| {
        let shape = op.body.op(inner).def(cx).and_then(|def| def.shape.as_deref());
        shape.is_none_or(|shape| shape.has_interface("ParallelCombiningOpInterface"))
    };
    let entry = op.body.entry(op.regions()[0]);
    if entry.is_some_and(|entry| !op.body.block_ops(entry).all(combines)) {
        return Err(op.op_error(cx, "expected only ParallelCombiningOpInterface ops"));
    }
    Ok(())
}

/// That each region gives what the operation gives is checked for all operations with regions.
fn if_then_else(cx: &Context, op: OpRef<'_>) -> Checked {
    if op.results().len() > 0 && op.body.entry(op.regions()[1]).is_none() {
        return Err(op.op_error(cx, "must have an else block if defining values"));
    }
    Ok(())
}

fn index_switch(cx: &Context, op: OpRef<'_>) -> Checked {
    let cases = op.ints(cx, "cases");
    let regions = op.regions().len() - 1;
    let is_second = |&(at, case): &(usize, &i64)| cases[..at].contains(case);
    let message = if cases.len() != regions {
        Some(format!("has {regions} case regions but {} case values", cases.len()))
    } else {
        let second = cases.iter().enumerate().find(is_second);
        second.map(|(_, case)| format!("has duplicate case value: {case}"))
    };
    problem(cx, op, message)?;
    (0..=regions).try_for_each(|region| end_of_case(cx, op, region))
}

/// Checks that a region of a `scf.index_switch` gives what the operation gives.
fn end_of_case(cx: &Context, op: OpRef<'_>, region: usize) -> Checked {
    let name = match region {
        0 => "default region".to_owned(),
        _ => format!("case region #{}", region - 1),
    };
    let Some(end) = end(op, region) else { return Ok(()) };
    if YieldOp::view(cx, end).is_none() {
        let got = cx.op_name(end.name());
        let message = format!("expected region to end with scf.yield, but got {got}");
        return Err(op.op_error(cx, &message));
    }
    let (wanted, given) = (op.result_types(), end.operand_types());
    if wanted.len() != given.len() {
        let message = format!(
            "expected each region to return {} values, but {name} returns {}",
            wanted.len(),
            given.len()
        );
        return Err(op.op_error(cx, &message).note(end.loc(), "see yield operation here"));
    }
    let mut pairs = wanted.zip(given).enumerate();
    let Some((at, (wanted, given))) = pairs.find(|(_, (wanted, given))| wanted != given) else {
        return Ok(());
    };
    let message = format!("expected result #{at} of each region to be {}", cx.quoted(wanted));
    let note = format!("{name} returns {} here", cx.quoted(given));
    Err(op.op_error(cx, &message).note(end.loc(), note))
}

/// Finds the end of a region, which has to be of one kind.
fn wanted_end<'a>(
    cx: &Context,
    op: OpRef<'a>,
    region: usize,
    name: &str,
    message: &str,
) -> Checked<OpRef<'a>> {
    match end(op, region) {
        Some(end) if cx.op_name(end.name()) == name => Ok(end),
        Some(end) => Err(op.op_error(cx, message).note(end.loc(), "terminator here")),
        None => Err(op.op_error(cx, message)),
    }
}

fn parallel(cx: &Context, op: OpRef<'_>) -> Checked {
    let steps = ParallelOp(op).step(cx);
    let (args, count) = (arg_types(op, 0), steps.len());
    let step = |value| op.body.constant(cx, value).and_then(|step| cx.as_i64(step));
    let message = if count == 0 {
        Some("needs at least one tuple element for lowerBound, upperBound and step".to_owned())
    } else if steps.clone().filter_map(step).any(|step| step <= 0) {
        Some("constant step operand must be positive".to_owned())
    } else if args.len() != count {
        Some(format!(
            "expects the same number of induction variables: {} as bound and step values: {count}",
            args.len()
        ))
    } else {
        args.clone()
            .any(|ty| ty != Type::INDEX)
            .then(|| "expects arguments for the induction variable to be of index type".to_owned())
    };
    problem(cx, op, message)?;
    let message = "expects body to terminate with 'scf.reduce'";
    results_of_parallel(cx, op, wanted_end(cx, op, 0, "scf.reduce", message)?)
}

/// Checks that what a `scf.parallel` gives fits what is reduced at its end.
fn results_of_parallel(cx: &Context, op: OpRef<'_>, end: OpRef<'_>) -> Checked {
    let (results, reductions) = (op.results().len(), end.regions().len());
    let inits = ParallelOp(op).init_vals(cx).len();
    let other = if results != reductions {
        format!("reductions: {reductions}")
    } else if results != inits {
        format!("initial values: {inits}")
    } else {
        String::new()
    };
    if !other.is_empty() {
        let message =
            format!("expects number of results: {results} to be the same as number of {other}");
        return Err(op.op_error(cx, &message));
    }
    // If there are fewer or more, the check of the end says so.
    if end.operands().len() != inits {
        return Ok(());
    }
    let mut pairs = end.operand_types().zip(op.result_types()).enumerate();
    let Some((at, (operand, result))) = pairs.find(|(_, (operand, result))| operand != result)
    else {
        return Ok(());
    };
    let (operand, result) = (cx.quoted(operand), cx.quoted(result));
    let message = format!(
        "expects type of {at}-th reduction operand: {operand} to be the same as the {at}-th result \
         type: {result}"
    );
    Err(end.op_error(cx, &message))
}

fn reduce(cx: &Context, op: OpRef<'_>) -> Checked {
    let (regions, operands) = (op.regions().len(), op.operands().len());
    if regions != operands {
        let message = format!(
            "expects number of reduction regions: {regions} to be the same as number of reduction \
             operands: {operands}"
        );
        return Err(op.op_error(cx, &message));
    }
    for (at, ty) in op.operand_types().enumerate() {
        let message = match end(op, at) {
            None => format!("{at}-th reduction has an empty body"),
            Some(_) if !arg_types(op, at).eq([ty, ty]) => {
                let ty = cx.quoted(ty);
                format!(
                    "expected two block arguments with type {ty} in the {at}-th reduction region"
                )
            }
            Some(end) if cx.op_name(end.name()) != "scf.reduce.return" => {
                "reduction bodies must be terminated with an 'scf.reduce.return' op".to_owned()
            }
            Some(_) => continue,
        };
        return Err(op.op_error(cx, &message));
    }
    Ok(())
}

fn reduce_return(cx: &Context, op: OpRef<'_>) -> Checked {
    let block = op.body.block_of(op.id);
    let wanted = block.and_then(|block| op.body.args(block).first());
    match wanted.map(|&arg| op.body.type_of(arg)) {
        Some(wanted) if op.operand_types().next() != Some(wanted) => {
            let wanted = cx.quoted(wanted);
            let message = format!("must have type {wanted} (the type of the reduction inputs)");
            Err(op.op_error(cx, &message))
        }
        _ => Ok(()),
    }
}

fn while_loop(cx: &Context, op: OpRef<'_>) -> Checked {
    for (region, name, end) in [(0, "before", "scf.condition"), (1, "after", "scf.yield")] {
        let message = format!("expects the '{name}' region to terminate with '{end}'");
        wanted_end(cx, op, region, end, &message)?;
    }
    Ok(())
}
