//! Passes that use one part of the core each: `mlir/test/lib/IR/*.cpp`.

use std::sync::Arc;

use forklift_ir::Context;
use forklift_ir::body::{BlockId, Body, Mapping, OpId, OpRef, Place};
use forklift_ir::data::{Attr, AttrData, Location};
use forklift_ir::declare::Effect;
use forklift_ir::dialect::Trait;
use forklift_ir::effects::Touch;
use forklift_ir::equal::{Also, is_equal_in};
use forklift_ir::location::{Checked, Diagnostic, Loc, Severity};
use forklift_ir::rewrite::{Listener, Rewriter};
use forklift_ir::symbol::ops_directly_in;
use forklift_passes::options::{Kind, OptionDef};
use forklift_passes::pass::{Failed, Job, Pass};

use super::walk;

pub fn passes() -> Vec<Pass> {
    let new_distinct = "Test the creation of distinct attributes";
    let filters =
        OptionDef::list("filters", Kind::Text, "Specifies the diagnostic file name filters.");
    vec![
        Pass::new("test-clone", "Test clone of op", copy_all).only_on_functions(),
        Pass::new("test-distinct-attrs", new_distinct, make_distinct).only_on("func.func"),
        Pass::new("test-operations-equality", "Test operations equality.", compare)
            .only_on("builtin.module"),
        Pass::new("test-side-effects", "Test side effects interfaces", show_effects)
            .only_on("builtin.module"),
        Pass::new("test-take-body", "Test Region's takeBody", take_body).only_on("builtin.module"),
        Pass::with_options(
            "test-diagnostic-filter",
            "Test diagnostic filtering support.",
            [filters],
            |setup| {
                let filters: Vec<String> = setup.options.texts("filters");
                Ok(Box::new(move |job| {
                    filter_messages(job, &filters);
                    Ok(())
                }))
            },
        )
        .only_on_symbols(),
    ]
}

/// Notes the name of each operation that is new.
struct Names(String);

impl Listener for Names {
    fn inserted(&mut self, cx: &Context, body: &Body, op: OpId) {
        self.0 += &format!("notifyOperationInserted: {}\n", cx.op_name(body.name(op)));
    }
}

/// Does all in a function once more, with what it gives the first time.
fn copy_all(job: &mut Job<'_>) -> Result<(), Failed> {
    let body = &mut *job.body;
    let &[region] = body.regions(job.op) else { return Ok(()) };
    let Some(block) = body.single_block(region) else { return Ok(()) };
    let Some(end) = body.last_op(block) else { return Ok(()) };
    let Some(mut map) = given_for_arguments(body, block, end) else { return Ok(()) };
    let mut names = Names(String::new());
    let ops: Vec<_> = body.block_ops(block).collect();
    let mut rewriter = Rewriter::new(job.cx, body, &mut names, Place::End(block));
    for op in ops {
        rewriter.copy(op, &mut map);
    }
    body.erase(end);
    job.print(names.0);
    Ok(())
}

/// What a block gives at its end in the place of its arguments, if it has the same types.
fn given_for_arguments(body: &Body, block: BlockId, end: OpId) -> Option<Mapping> {
    let args = body.args(block);
    let types = args.iter().map(|&arg| body.type_of(arg));
    if !types.eq(body.operands(end).map(|given| body.type_of(given))) {
        return None;
    }
    let mut map = Mapping::default();
    map.values.extend(args.iter().copied().zip(body.operands(end)));
    Some(map)
}

fn make_distinct(job: &mut Job<'_>) -> Result<(), Failed> {
    let cx = job.cx;
    let region = job.body.regions(job.op)[0];
    for op in job.body.ops_inside(region) {
        let input = job.body.op(op).attr(cx, "distinct.input");
        if let Some(AttrData::Distinct { value, .. }) = input.map(|input| cx.attr_data(input)) {
            job.body.set_attr(cx, op, "distinct.output", cx.distinct(*value));
        }
    }
    Ok(())
}

/// Tells whether the last two operations of a module are equal.
fn compare(job: &mut Job<'_>) -> Result<(), Failed> {
    let cx = job.cx;
    let (a, b) = last_two(cx, job.target()).map_err(|error| job.fail(error))?;
    let first = job.body.op(a);
    let has = |name| first.attr(cx, name).is_some();
    let also = Also { places: has("strict_loc_check"), operand_order: has("ignore_commutativity") };
    let answer = if is_equal_in(cx, job.body, a, b, also) { "equals." } else { "NOT equals!" };
    let (name, attrs) = (cx.op_name(first.name()), first.body.attrs(first.id));
    job.print(format!("{name} with attr {} compares {answer}\n", cx.show_attr(attrs)));
    Ok(())
}

fn last_two(cx: &Context, module: OpRef<'_>) -> Checked<(OpId, OpId)> {
    let ops: Vec<_> = ops_directly_in(module).collect();
    let has_more = module.attr(cx, "test.includes_setup").is_some();
    match ops[..] {
        [a, b] => Ok((a, b)),
        [.., a, b] if has_more => Ok((a, b)),
        _ => {
            let least = if has_more { "at least " } else { "" };
            let count = ops.len();
            let message = format!("expected {least}2 top-level ops in the module, got {count}");
            Err(module.error(cx, &message))
        }
    }
}

fn show_effects(job: &mut Job<'_>) -> Result<(), Failed> {
    let cx = job.cx;
    let mut said = Vec::new();
    let mut remark = |op: OpRef<'_>, text| {
        said.push(Diagnostic::new(Severity::Remark, op.loc(), text));
    };
    walk(job.target(), &mut |op| {
        let is_end = op.def(cx).is_some_and(|def| def.has(Trait::Terminator));
        let Some(touches) = op.touches(cx).filter(|_| !is_end) else { return };
        if touches.is_empty() {
            remark(op, "operation has no memory effects".to_owned());
        }
        touches.iter().for_each(|touch| remark(op, show_touch(cx, op, touch)));
    });
    walk(job.target(), &mut |op| {
        let has_it = op.def(cx).and_then(|def| def.shape.as_deref()).is_some_and(|shape| {
            shape.interfaces.iter().any(|name| name == "TestEffectOpInterface")
        });
        let is_unknown = cx.op_name(op.name()) == "test.unregistered_side_effect_op";
        let map = op.attr(cx, "effect_parameter").filter(|_| has_it || is_unknown);
        if let Some(map) = map {
            remark(op, format!("found a parametric effect with {}", cx.show_attr(map)));
        }
    });
    said.into_iter().for_each(|message| job.say(message));
    Ok(())
}

fn show_touch(cx: &Context, op: OpRef<'_>, touch: &Touch) -> String {
    let effect = match touch.effect {
        Effect::Allocate => "allocate",
        Effect::Free => "free",
        Effect::Read => "read",
        Effect::Write => "write",
    };
    let on = match (touch.value, touch.symbol) {
        (Some(value), _) => {
            if let Some(number) = op.results().position(|result| result == value) {
                format!(" on op result {number},")
            } else if let Some(number) = op.operands().position(|operand| operand == value) {
                format!(" on op operand {number},")
            } else {
                format!(" on block argument {},", op.body.index(value))
            }
        }
        (None, Some(symbol)) => format!(" on a symbol '{}',", cx.show_attr(symbol)),
        (None, None) => String::new(),
    };
    format!("found an instance of '{effect}'{on} on resource '{}'", touch.resource.name)
}

/// Gives the body of the second function to the first one.
fn take_body(job: &mut Job<'_>) -> Result<(), Failed> {
    let ops: Vec<_> = ops_directly_in(job.target()).collect();
    let [to, from] = ops[..] else {
        let error = job.target().error(job.cx, "Expected only two functions in test");
        return Err(job.fail(error));
    };
    let bodies = job.body.take_child(to).zip(job.body.take_child(from));
    let Some((mut old, mut new)) = bodies else { return Err(Failed) };
    let (a, b) = (Arc::make_mut(&mut old), Arc::make_mut(&mut new));
    swap_attributes(a, b);
    let blocks: Vec<_> = a.region_blocks(a.regions(a.root())[0]).collect();
    a.erase_blocks(&blocks);
    job.body.put_child(to, new);
    job.body.put_child(from, old);
    Ok(())
}

fn swap_attributes(a: &mut Body, b: &mut Body) {
    let of = |body: &Body| (body.properties(body.root()), body.attrs(body.root()));
    let (first, second) = (of(a), of(b));
    for (body, (properties, attrs)) in [(b, first), (a, second)] {
        body.set_properties(body.root(), properties);
        body.set_attrs(body.root(), attrs);
    }
}

/// Shows an error for each location in `test.loc`, at the first part of it that isn't in one of the
/// files to leave out.
fn filter_messages(job: &mut Job<'_>, filters: &[String]) {
    let cx = job.cx;
    let name = job.target().attr(cx, "sym_name").and_then(|name| cx.as_str(name)).unwrap_or("");
    job.show(format!("Test '{name}'\n"));
    let mut found = Vec::new();
    walk(job.target(), &mut |op| found.extend(op.attr(cx, "test.loc")));
    for loc in found {
        let loc = Loc::attribute(shown_part(cx, loc, filters).unwrap_or(loc));
        job.say(Diagnostic::error(loc, "test diagnostic"));
    }
}

fn shown_part(cx: &Context, loc: Attr, filters: &[String]) -> Option<Attr> {
    let AttrData::Location(location) = cx.attr_data(loc) else { return None };
    match location {
        Location::File { name, .. } => {
            let is_out = filters.iter().any(|filter| cx.text(*name).contains(filter));
            (!is_out).then_some(loc)
        }
        Location::CallSite { callee, caller } => match shown_part(cx, *callee, filters) {
            Some(_) => Some(loc),
            None => shown_part(cx, *caller, filters),
        },
        Location::Name { child, .. } => shown_part(cx, *child, filters),
        Location::Fused { parts, .. } => {
            parts.iter().find_map(|&part| shown_part(cx, part, filters))
        }
        Location::Unknown => None,
    }
}
