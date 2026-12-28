//! The `func` dialect: functions and calls.
//!
//! What a declaration can't hold follows `mlir/lib/Dialect/Func/IR/FuncOps.cpp` of LLVM 23.1.4.

use std::sync::Arc;

use forklift_ir::Context;
use forklift_ir::body::OpRef;
use forklift_ir::data::{Signature, Type, TypeData};
use forklift_ir::declare::load;
use forklift_ir::dialect::{Dialect, Trait};
use forklift_ir::interfaces::Next;
use forklift_ir::location::Checked;
use forklift_ir::symbol::{SymbolTable, symbol_name};

/// The dialect.
///
/// # Panics
/// Never: the declarations are part of the program, and tests read them.
#[must_use]
pub fn dialect() -> Dialect {
    let mut dialect = load(include_str!("func.toml")).expect("right declarations");
    let func = dialect.op_mut("func");
    func.traits.push(Trait::DefaultDialect);
    func.interfaces.function = Some(signature);
    func.verify_regions = Some(Arc::new(verify_returns));
    func.parse = Some(Arc::new(|r, op| {
        r.function(op, false, |cx, header| Ok(cx.function_type(&header.inputs(), &header.results)))
    }));
    func.print = Some(Arc::new(|p, op| p.function(op, false)));
    dialect.op_mut("call").interfaces.symbol_uses = Some(verify_call);
    let constant = dialect.op_mut("constant");
    constant.interfaces.symbol_uses = Some(verify_constant);
    constant.interfaces.result_names =
        Some(|_, op, set| op.results().for_each(|value| set(value, "f")));
    dialect
}

fn signature(cx: &Context, func: OpRef<'_>) -> Option<Signature> {
    match cx.type_data(cx.as_type(func.attr(cx, "function_type")?)?) {
        TypeData::Function { inputs, results } => Some((inputs.to_vec(), results.to_vec())),
        _ => None,
    }
}

/// Finds the function that an attribute of an operation names.
fn callee<'a>(
    cx: &'a Context,
    op: OpRef<'_>,
    attr: &str,
    table: &SymbolTable<'a>,
) -> Option<OpRef<'a>> {
    let found = table.find(cx, op.attr(cx, attr)?)?;
    (cx.op_name(found.name()) == "func.func").then_some(found)
}

fn verify_call(cx: &Context, call: OpRef<'_>, table: &SymbolTable<'_>) -> Checked {
    let Some((name, _)) = call.attr(cx, "callee").and_then(|callee| cx.as_symbol(callee)) else {
        return Err(call.op_error(cx, "requires a 'callee' symbol reference attribute"));
    };
    let found = callee(cx, call, "callee", table).and_then(|func| signature(cx, func));
    let Some((inputs, results)) = found else {
        let message = format!("'{}' does not reference a valid function", cx.text(name));
        return Err(call.op_error(cx, &message));
    };
    let given: Vec<_> = call.operand_types().collect();
    if inputs.len() != given.len() {
        return Err(call.op_error(cx, "incorrect number of operands for callee"));
    }
    if let Some(at) = first_difference(&given, &inputs) {
        let (want, got) = (cx.quoted(inputs[at]), cx.quoted(given[at]));
        let message = format!(
            "operand type mismatch: expected operand type {want}, but provided {got} for operand \
             number {at}"
        );
        return Err(call.op_error(cx, &message));
    }
    verify_call_results(cx, call, &results)
}

fn verify_call_results(cx: &Context, call: OpRef<'_>, wanted: &[Type]) -> Checked {
    let own: Vec<_> = call.result_types().collect();
    if wanted.len() != own.len() {
        return Err(call.op_error(cx, "incorrect number of results for callee"));
    }
    let Some(at) = first_difference(&own, wanted) else { return Ok(()) };
    let shown =
        |types: &[Type]| types.iter().map(|&ty| cx.quoted(ty)).collect::<Vec<_>>().join(", ");
    let error = call.op_error(cx, &format!("result type mismatch at index {at}"));
    let error = error.note(call.loc(), format!("      op result types: {}", shown(&own)));
    Err(error.note(call.loc(), format!("function result types: {}", shown(wanted))))
}

fn first_difference(some: &[Type], others: &[Type]) -> Option<usize> {
    some.iter().zip(others).position(|(one, other)| one != other)
}

fn verify_constant(cx: &Context, op: OpRef<'_>, table: &SymbolTable<'_>) -> Checked {
    let Some(func) = callee(cx, op, "value", table) else {
        let name = op.attr(cx, "value").and_then(|value| cx.as_symbol(value));
        let name = name.map_or("", |(name, _)| cx.text(name));
        return Err(op.op_error(cx, &format!("reference to undefined function '{name}'")));
    };
    let ty = func.attr(cx, "function_type").and_then(|ty| cx.as_type(ty));
    if op.result_types().next() != ty {
        return Err(op.op_error(cx, "reference to function with mismatched type"));
    }
    Ok(())
}

/// Checks that what the ends of the body give fits the results of the function.
fn verify_returns(cx: &Context, func: OpRef<'_>) -> Checked {
    let Some((_, results)) = signature(cx, func) else { return Ok(()) };
    let name = symbol_name(cx, func).map_or("", |name| cx.text(name));
    let ends = func.region_ends(cx).into_iter();
    ends.map(|(_, end)| func.body.op(end))
        .try_for_each(|end| verify_return(cx, end, name, &results))
}

fn verify_return(cx: &Context, end: OpRef<'_>, func: &str, results: &[Type]) -> Checked {
    let Some(rule) = end.region_end(cx) else { return Ok(()) };
    let given = end.operands_in((rule.operands)(cx, end, Next::After));
    let given: Vec<_> = given.into_iter().map(|value| end.body.type_of(value)).collect();
    if given.len() != results.len() {
        let message = format!(
            "has {} operands, but enclosing function (@{func}) returns {}",
            given.len(),
            results.len()
        );
        return Err(end.op_error(cx, &message));
    }
    let Some(at) = first_difference(&given, results) else { return Ok(()) };
    let message = format!(
        "type of return operand {at} ({}) doesn't match function result type ({}) in function \
         @{func}",
        cx.quoted(given[at]),
        cx.quoted(results[at])
    );
    Err(end.error(cx, &message))
}
