//! Passes that change what functions take and give: `mlir/test/lib/IR/TestFunc.cpp`.

use forklift_ir::Context;
use forklift_ir::body::{Body, OpId, OpRef};
use forklift_ir::data::{Attr, AttrData, Signature};
use forklift_ir::function::{Part, is_external, set_arguments, set_results};
use forklift_ir::location::Loc;
use forklift_ir::symbol::{SymbolTable, ops_directly_in};
use forklift_passes::pass::{Failed, Job, Pass};

pub fn passes() -> Vec<Pass> {
    let pass = |name: &str, summary: &str, run: fn(&mut Job<'_>, OpId) -> Result<(), Failed>| {
        let each = move |job: &mut Job<'_>| {
            let all: Vec<_> = ops_directly_in(job.target()).collect();
            let is_function = |&op: &OpId| job.body.op(op).signature(job.cx).is_some();
            let functions: Vec<_> = all.into_iter().filter(is_function).collect();
            functions.into_iter().try_for_each(|op| run(job, op))
        };
        Pass::new(name, summary, each).only_on("builtin.module")
    };
    vec![
        pass("test-func-insert-arg", "Test inserting func args.", |job, op| {
            let kept = signature(job, op).0.len();
            insert(job, op, "test.insert_args", kept, set_arguments);
            Ok(())
        }),
        pass("test-func-insert-result", "Test inserting func results.", |job, op| {
            let kept = signature(job, op).1.len();
            insert(job, op, "test.insert_results", kept, set_results);
            Ok(())
        }),
        pass("test-func-erase-arg", "Test erasing func args.", erase_arguments),
        pass("test-func-erase-result", "Test erasing func results.", |job, op| {
            let count = signature(job, op).1.len();
            let marked = marked(job.cx, job.body.op(op), "res_attrs", "test.erase_this_result");
            set_results(job.cx, job.body, op, &all_but(count, &marked));
            Ok(())
        }),
        pass("test-func-set-type", "Test FunctionOpInterface::setType.", set_type),
    ]
}

fn signature(job: &Job<'_>, op: OpId) -> Signature {
    job.body.op(op).signature(job.cx).unwrap_or_default()
}

type SetParts = fn(&Context, &mut Body, OpId, &[Part]) -> Option<()>;

/// Adds what an attribute lists: for each new part the number of the one that it goes before, its
/// type, and perhaps attributes and a location.
fn insert(job: &mut Job<'_>, op: OpId, name: &str, kept: usize, set: SetParts) {
    let cx = job.cx;
    let list = job.body.op(op).attr(cx, name).and_then(|list| cx.as_array(list));
    let Some(list) = list.filter(|list| !list.is_empty()) else { return };
    let new: Vec<_> = list.iter().filter_map(|&entry| new_part(cx, entry)).collect();
    let mut parts = Vec::new();
    for at in 0..=kept {
        parts.extend(new.iter().filter(|&&(before, _)| before == at).map(|&(_, part)| part));
        parts.extend((at < kept).then_some(Part::Kept(at)));
    }
    job.body.remove_attr(cx, op, name);
    set(cx, job.body, op, &parts);
}

fn new_part(cx: &Context, entry: Attr) -> Option<(usize, Part)> {
    let entry = cx.as_array(entry)?;
    let before = usize::try_from(cx.as_i64(*entry.first()?)?).ok()?;
    let ty = cx.as_type(*entry.get(1)?)?;
    let attrs = entry.get(2).copied().unwrap_or(Attr::EMPTY);
    let loc = entry.get(3).map_or(Loc::UNKNOWN, |&attr| Loc::attribute(attr));
    Some((before, Part::New { ty, attrs, loc }))
}

/// The numbers of the arguments or results that have an attribute.
fn marked(cx: &Context, op: OpRef<'_>, lists: &str, name: &str) -> Vec<usize> {
    let lists = op.attr(cx, lists).and_then(|lists| cx.as_array(lists)).unwrap_or_default();
    let has_it = |entry: &(usize, &Attr)| cx.entry(*entry.1, name).is_some();
    lists.iter().enumerate().filter(has_it).map(|(at, _)| at).collect()
}

fn all_but(count: usize, gone: &[usize]) -> Vec<Part> {
    (0..count).filter(|at| !gone.contains(at)).map(Part::Kept).collect()
}

fn erase_arguments(job: &mut Job<'_>, op: OpId) -> Result<(), Failed> {
    let cx = job.cx;
    let this = job.body.op(op);
    let marked = marked(cx, this, "arg_attrs", "test.erase_this_arg");
    let entry = this.regions().first().and_then(|&region| this.body.entry(region));
    let is_used = |at: &usize| {
        let entry = entry.filter(|_| !is_external(this));
        entry.is_some_and(|entry| !this.body.is_unused(this.body.args(entry)[*at]))
    };
    let problem =
        |at: usize| this.error(cx, &format!("cannot erase argument {at} which still has uses"));
    let problems: Vec<_> = marked.iter().copied().filter(is_used).map(problem).collect();
    if !problems.is_empty() {
        problems.into_iter().for_each(|problem| job.say(problem));
        return Err(Failed);
    }
    let count = signature(job, op).0.len();
    set_arguments(cx, job.body, op, &all_but(count, &marked));
    Ok(())
}

/// Gives a function the type of another one.
fn set_type(job: &mut Job<'_>, op: OpId) -> Result<(), Failed> {
    let cx = job.cx;
    let Some(name) = job.body.op(op).attr(cx, "test.set_type_from") else { return Ok(()) };
    let table = SymbolTable::new(cx, job.target());
    let like = table.find(cx, name).and_then(|other| other.signature(cx));
    let Some(like) = like else { return Err(Failed) };
    let now = signature(job, op);
    let parts = |old: usize, new: &[forklift_ir::data::Type]| -> Vec<Part> {
        let part = |(at, &ty): (usize, _)| match at < old {
            true => Part::Kept(at),
            false => Part::New { ty, attrs: Attr::EMPTY, loc: Loc::UNKNOWN },
        };
        new.iter().enumerate().map(part).collect()
    };
    // The attributes of those that stay are kept, whatever their types will be.
    let (inputs, results) = (parts(now.0.len(), &like.0), parts(now.1.len(), &like.1));
    set_arguments(cx, job.body, op, &inputs);
    set_results(cx, job.body, op, &results);
    let ty = cx.attr(AttrData::Type(cx.function_type(&like.0, &like.1)));
    job.body.set_attr(cx, op, "function_type", ty);
    Ok(())
}
