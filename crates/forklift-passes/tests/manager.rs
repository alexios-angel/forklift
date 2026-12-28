//! What the pass manager does with passes: where they run, what they may leave behind, and what
//! happens if one fails.

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use forklift_ir::Context;
use forklift_ir::body::{Body, OpRef};
use forklift_ir::data::Attr;
use forklift_ir::location::Diagnostic;
use forklift_ir::text::{PrintOptions, parse, print_op};
use forklift_passes::options::{Kind, OptionDef};
use forklift_passes::pass::{Failed, Pass};
use forklift_passes::pipeline::{Nesting, Pipeline, Registry};
use forklift_passes::run::{Ready, Settings};

const FUNCTIONS: &str = "
func.func @a(%x: i32) -> i32 {
  %0 = arith.addi %x, %x : i32
  %1 = arith.addi %x, %x : i32
  %2 = arith.muli %0, %1 : i32
  return %2 : i32
}
module @inner {
  func.func @b() {
    return
  }
}
func.func private @c()
func.func @d(%x: i32) {
  %0 = arith.addi %x, %x : i32
  return
}
";

fn context() -> Context {
    let dialects = vec![forklift_arith::dialect(), forklift_func::dialect()];
    Context::new(dialects).with_unregistered(true)
}

fn read(cx: &Context, text: &str) -> Body {
    let source = cx.add_source("t", text);
    parse(cx, source, 0..text.len()).unwrap_or_else(|errors| panic!("{}", errors[0].render(cx)))
}

fn symbol(cx: &Context, op: OpRef<'_>) -> String {
    let name = op.attr(cx, "sym_name").map_or(String::new(), |name| cx.show_attr(name));
    name.trim_matches('"').to_owned()
}

/// Says the name of what it runs on.
fn name_it() -> Pass {
    Pass::new("name", "Say the name", |job| {
        let name = symbol(job.cx, job.target());
        job.say(job.target().error(job.cx, &name));
        Ok(())
    })
    .counting(&[("runs", "How often it ran")])
}

/// Fails for the function with the name that its option gives.
fn fail_at() -> Pass {
    let options = [OptionDef::new("at", Kind::Text, "a", "The function")];
    Pass::with_options("fail", "Fail", options, |setup| {
        let at = setup.options.text("at").to_owned();
        Ok(Box::new(move |job| {
            let is_it = symbol(job.cx, job.target()) == at;
            if is_it { Err(job.fail(job.target().op_error(job.cx, "is bad"))) } else { Ok(()) }
        }))
    })
}

/// Leaves a function behind whose type says something else than its body.
fn break_it() -> Pass {
    Pass::new("break", "Leave something wrong", |job| {
        let ty = job.cx.type_attr(job.cx.function_type(&[], &[]));
        job.body.set_attr(job.cx, job.op, "function_type", ty);
        Ok(())
    })
    .only_on("func.func")
}

fn registry() -> Registry {
    let own = [name_it(), fail_at(), break_it()];
    let all = forklift_passes::all().into_iter().chain(own);
    Registry { passes: all.map(Arc::new).collect(), ..Registry::default() }
}

/// What the passes said, one message per line, and whether all went well.
fn run(text: &str, pipeline: &str, settings: &Settings<'_>) -> (bool, String, String) {
    let cx = context();
    let mut body = read(&cx, text);
    let root = body.root();
    let registry = registry();
    let pipeline = registry.parse(pipeline).unwrap_or_else(|error| panic!("{error}"));
    let ready = Ready::new(&cx, &registry, pipeline).unwrap_or_else(|error| panic!("{error}"));
    let result = ready.run(&cx, &mut body, root, settings);
    let is_good = result.is_ok();
    let said: Vec<Diagnostic> = result.unwrap_or_else(|said| said);
    let said: Vec<_> = said.iter().map(|one| one.message.clone()).collect();
    (is_good, said.join("\n"), print_op(&cx, body.op(root), &PrintOptions::default()))
}

fn said(pipeline: &str) -> (bool, String) {
    let (is_good, said, _) = run(FUNCTIONS, pipeline, &Settings::default());
    (is_good, said)
}

#[test]
fn passes_run_on_what_is_directly_inside() {
    assert_eq!(said("builtin.module(name)"), (true, String::new()));
    assert_eq!(said("builtin.module(func.func(name))"), (true, "a\nc\nd".into()));
    assert_eq!(said("builtin.module(builtin.module(name,func.func(name)))").1, "inner\nb");
    assert_eq!(said("builtin.module(any(name))").1, "a\ninner\nc\nd");
}

/// Passes for the same functions are done with one after the other for each function. So the first
/// function has had all of its passes before the second one gets any, and the messages show it.
#[test]
fn pipelines_that_follow_each_other_become_one() {
    let twice = "a\na\nc\nc\nd\nd";
    assert_eq!(said("builtin.module(func.func(name),func.func(name))").1, twice);
    // One for the module in between keeps them apart.
    let apart = "a\nc\nd\n\na\nc\nd";
    assert_eq!(said("builtin.module(func.func(name),name,func.func(name))").1, apart);
    // One for any operation would come too early for functions.
    let any = "a\nc\nd\na\ninner\nc\nd";
    assert_eq!(said("builtin.module(func.func(name),any(name))").1, any);
}

#[test]
fn the_number_of_threads_changes_nothing() {
    let pipeline = "builtin.module(func.func(name,canonicalize,cse,name),any(name))";
    let with = |threads| run(FUNCTIONS, pipeline, &Settings { threads, ..Settings::default() });
    let one = with(1);
    assert!(one.0 && one.2.matches("arith.addi").count() == 1, "{}", one.2);
    for threads in [2, 3, 8] {
        assert_eq!(with(threads), one, "{threads} threads");
    }
}

#[test]
fn a_failure_ends_the_work_after_the_others_had_their_turn() {
    let (is_good, said) = said("builtin.module(func.func(name,fail{at=a},name),name)");
    assert!(!is_good);
    // `a` ends at its failure, the other functions go on, and the module gets no pass any more.
    assert_eq!(said, "a\n'func.func' op is bad\nc\nc\nd\nd");
}

#[test]
fn what_a_pass_leaves_behind_is_checked() {
    let text = "func.func @a(%x: i32) {\n  return\n}";
    let (is_good, said, _) =
        run(text, "builtin.module(func.func(break,name))", &Settings::default());
    let wanted = "'func.func' op entry block must have 0 arguments to match function signature";
    assert_eq!((is_good, said.as_str()), (false, wanted), "and the next pass doesn't run");
    let unchecked = Settings { check: false, ..Settings::default() };
    let (is_good, said, _) = run(text, "builtin.module(func.func(break,name))", &unchecked);
    assert_eq!((is_good, said.as_str()), (true, "a"));
}

#[test]
fn a_run_can_be_stopped() {
    let stop = AtomicBool::new(false);
    let settings = Settings { stop: Some(&stop), ..Settings::default() };
    assert!(run(FUNCTIONS, "builtin.module(name)", &settings).0);
    stop.store(true, Ordering::Relaxed);
    assert_eq!(run(FUNCTIONS, "builtin.module(func.func(name))", &settings).1, "");
    assert!(!run(FUNCTIONS, "builtin.module(name)", &settings).0);
}

#[test]
fn a_pass_needs_an_operation_that_stands_alone() {
    let cx = context();
    let (registry, mut body) = (registry(), read(&cx, "\"x.y\"() ({\n}) : () -> ()"));
    let root = body.root();
    let mut pipeline = Pipeline::on("builtin.module");
    let mut inside = Pipeline::on("x.y");
    inside.add(name_it(), Nesting::Explicit).unwrap();
    pipeline.add_inside(inside);
    let ready = Ready::new(&cx, &registry, pipeline).unwrap();
    let said = ready.run(&cx, &mut body, root, &Settings::default()).unwrap_err();
    let wanted = "'x.y' op trying to schedule a pass on an unregistered operation";
    assert_eq!(said[0].message, wanted);
    let other = registry.parse("func.func(name)").unwrap();
    let ready = Ready::new(&cx, &registry, other).unwrap();
    let said = ready.run(&cx, &mut body, root, &Settings::default()).unwrap_err();
    let wanted = "can't run 'func.func' pass manager on 'builtin.module' op";
    assert_eq!(said[0].message, wanted);
}

#[test]
fn the_text_of_a_pipeline_comes_back() {
    let registry = registry();
    let text = "builtin.module(func.func(name,fail{at=b}),any(name),cse)";
    let pipeline = registry.parse(text).unwrap();
    assert_eq!(pipeline.to_string(), text);
    assert_eq!(registry.parse(&pipeline.pretty()).unwrap(), pipeline);
    let error = |text: &str| registry.parse(text).unwrap_err();
    assert!(error("builtin.module(nmae)").contains("'nmae' does not refer to a registered pass"));
    assert!(error("builtin.module(fail{att=b})").contains("no such option att"));
    assert!(error("builtin.module(break)").contains("Can't add pass 'break' restricted to"));
    assert!(error("name").contains("wrapped with the anchor operation type"));
}

/// Attributes that a pass sets are there afterwards, also on an operation with a body of its own.
#[test]
fn a_pass_may_change_the_attributes_of_its_operation() {
    let mark = Pass::new("mark", "Mark it", |job| {
        job.body.set_attr(job.cx, job.op, "x.mark", Attr::UNIT);
        Ok::<(), Failed>(())
    });
    let cx = context();
    let mut body = read(&cx, "func.func @a() {\n  return\n}");
    let root = body.root();
    let mut pipeline = Pipeline::on("builtin.module");
    let mut inside = Pipeline::on("func.func");
    inside.add(mark, Nesting::Explicit).unwrap();
    pipeline.add_inside(inside);
    let ready = Ready::new(&cx, &Registry::default(), pipeline).unwrap();
    assert!(ready.run(&cx, &mut body, root, &Settings::default()).is_ok());
    let text = print_op(&cx, body.op(root), &PrintOptions::default());
    assert!(text.contains("func.func @a() attributes {x.mark}"), "{text}");
}

/// Runs passes from this crate, and gives what they said and what they left.
fn run_own(text: &str, passes: &str) -> (String, String) {
    let cx = context();
    let mut body = read(&cx, text);
    let root = body.root();
    let mut registry = Registry::default();
    registry.passes.extend(forklift_passes::all().into_iter().map(Into::into));
    let pipeline = registry.parse(passes).unwrap();
    let ready = Ready::new(&cx, &registry, pipeline).unwrap();
    let said = ready.run(&cx, &mut body, root, &Settings::default()).unwrap_or_else(|said| said);
    let said = said.iter().map(|one| one.message.as_str()).collect::<String>();
    let options = PrintOptions { locations: true, ..PrintOptions::default() };
    (said, print_op(&cx, body.op(root), &options))
}

#[test]
fn places_can_be_forgotten() {
    let text = "func.func @f(%a: i1) {
        \"a.b\"() ({
        ^bb0(%b: i1):
          \"a.c\"() : () -> ()
        }) : () -> ()
        return
      }";
    let (_, before) = run_own(text, "builtin.module()");
    assert!(before.contains("loc(\"t\":"), "{before}");
    let (_, after) = run_own(text, "builtin.module(strip-debuginfo)");
    assert!(!after.contains("\"t\""), "{after}");
}

#[test]
fn a_symbol_that_an_unknown_operation_may_use_stays() {
    let text = "func.func private @unused()
      \"own.table\"() ({ }) : () -> ()";
    let (said, after) = run_own(text, "builtin.module(symbol-dce)");
    assert!(said.starts_with("operation contains potentially unknown symbol table"), "{said}");
    assert!(after.contains("@unused"));
    let (said, after) = run_own("func.func private @unused()", "builtin.module(symbol-dce)");
    assert!(said.is_empty() && !after.contains("@unused"), "{said}{after}");
}

#[test]
fn only_what_is_directly_inside_is_cleaned_if_asked() {
    let text = "func.func @f() {
        %0 = arith.constant 0 : i32
        return
      }
      %1 = arith.constant 1 : i32";
    let (_, all) = run_own(text, "builtin.module(trivial-dce)");
    assert_eq!(all.matches("arith.constant").count(), 0, "{all}");
    let (_, outer) = run_own(text, "builtin.module(trivial-dce{recursive=false})");
    assert_eq!(outer.matches("arith.constant").count(), 1, "{outer}");
}

#[test]
fn a_module_can_be_shown_between_passes() {
    let (said, _) =
        run_own("func.func private @f()", "builtin.module(func.func(print-ir{label=X}))");
    assert!(said.starts_with("// -----// IR Dump X //----- //\nfunc.func private @f()"), "{said}");
}
