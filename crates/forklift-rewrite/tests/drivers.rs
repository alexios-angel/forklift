//! Functions before and after the drivers worked on them. What comes out is what `mlir-opt` 23.1.4
//! gives for the same text with `--canonicalize` or `--cse`.

use std::sync::atomic::{AtomicBool, Ordering};

use forklift_ir::Context;
use forklift_ir::body::{Body, OpState};
use forklift_ir::rewrite::{Pattern, Silent};
use forklift_ir::text::{PrintOptions, parse, print_op};
use forklift_ir::verify::verify;
use forklift_rewrite::cse;
use forklift_rewrite::greedy::{Config, Done, Tidy, Which, run};
use forklift_rewrite::patterns::Patterns;

fn context() -> Context {
    let dialects = vec![
        forklift_arith::dialect(),
        forklift_cf::dialect(),
        forklift_func::dialect(),
        forklift_scf::dialect(),
        forklift_ub::dialect(),
    ];
    Context::new(dialects).with_unregistered(true)
}

fn read(cx: &Context, text: &str) -> Body {
    let source = cx.add_source("t", text);
    parse(cx, source, 0..text.len()).unwrap_or_else(|errors| panic!("{}", errors[0].render(cx)))
}

/// The text of a module that has to be right, without the module around it.
fn show(cx: &Context, body: &Body) -> String {
    let root = body.op(body.root());
    verify(cx, root).unwrap_or_else(|error| panic!("{}", error.render(cx)));
    let text = print_op(cx, root, &PrintOptions::default());
    let lines: Vec<_> = text.lines().collect();
    let inside = lines[1..lines.len() - 1].iter();
    inside.map(|line| line.strip_prefix("  ").unwrap_or(line).to_owned() + "\n").collect()
}

fn tidy(text: &str) -> String {
    let cx = context();
    let mut body = read(&cx, text);
    let patterns = Patterns::new(&cx, Patterns::canonical(&cx, |_| true));
    let root = body.root();
    assert!(run(&cx, &mut body, root, &patterns, &Config::default()).finished);
    let after = show(&cx, &body);
    let again = run(&cx, &mut body, root, &patterns, &Config::default());
    assert_eq!(again, Done { changed: false, finished: true }, "nothing is left to do");
    after
}

#[test]
fn constants_are_computed_and_kept_once() {
    let after = tidy(
        "func.func @f(%a: i32) -> (i32, i32) {
           \"x.use\"(%a) : (i32) -> ()
           %0 = arith.constant 2 : i32
           %1 = arith.constant 3 : i32
           %2 = arith.addi %0, %1 : i32
           %3 = arith.constant 5 : i32
           %4 = arith.muli %2, %3 : i32
           %5 = arith.addi %0, %a : i32
           return %4, %5 : i32, i32
         }",
    );
    let wanted = "\
func.func @f(%arg0: i32) -> (i32, i32) {
  %c25_i32 = arith.constant 25 : i32
  %c2_i32 = arith.constant 2 : i32
  \"x.use\"(%arg0) : (i32) -> ()
  %0 = arith.addi %arg0, %c2_i32 : i32
  return %c25_i32, %0 : i32, i32
}
";
    assert_eq!(after, wanted);
}

/// Nobody knows whether an operation without a declaration can use constants from outside.
#[test]
fn an_unknown_region_keeps_its_own_constants() {
    let after = tidy(
        "func.func @f(%a: i32) {
           %0 = arith.constant 1 : i32
           \"x.region\"() ({
             %1 = arith.constant 1 : i32
             \"x.use\"(%1, %0) : (i32, i32) -> ()
             %2 = arith.addi %a, %1 : i32
           }) : () -> ()
           return
         }",
    );
    let wanted = "\
func.func @f(%arg0: i32) {
  %c1_i32 = arith.constant 1 : i32
  \"x.region\"() ({
    %c1_i32_0 = arith.constant 1 : i32
    \"x.use\"(%c1_i32_0, %c1_i32) : (i32, i32) -> ()
  }) : () -> ()
  return
}
";
    assert_eq!(after, wanted);
}

#[test]
fn what_is_never_reached_goes_also_if_it_uses_itself() {
    let after = tidy(
        "func.func @f(%a: i32) -> i32 {
           return %a : i32
         ^bb1:
           %0 = arith.addi %1, %a : i32
           cf.br ^bb2
         ^bb2:
           %1 = arith.addi %0, %a : i32
           cf.br ^bb1
         }",
    );
    assert_eq!(after, "func.func @f(%arg0: i32) -> i32 {\n  return %arg0 : i32\n}\n");
}

/// An argument that only computes itself anew in each round isn't needed, nor what is passed for it.
#[test]
fn arguments_that_only_use_each_other_go() {
    let after = tidy(
        "func.func @f(%c: i1, %a: i32) {
           cf.br ^bb1(%a, %a : i32, i32)
         ^bb1(%x: i32, %y: i32):
           %0 = arith.addi %x, %a : i32
           \"x.body\"() : () -> ()
           cf.cond_br %c, ^bb1(%0, %y : i32, i32), ^bb2
         ^bb2:
           return
         }",
    );
    let wanted = "\
func.func @f(%arg0: i1, %arg1: i32) {
  cf.br ^bb1
^bb1:  // 2 preds: ^bb0, ^bb1
  \"x.body\"() : () -> ()
  cf.cond_br %arg0, ^bb1, ^bb2
^bb2:  // pred: ^bb1
  return
}
";
    assert_eq!(after, wanted);
}

const BLOCKS: &str = "func.func @f(%c: i1, %a: i32, %b: i32) {
  cf.cond_br %c, ^bb1, ^bb2
^bb1:
  \"x.one\"(%a, %b, %a) : (i32, i32, i32) -> ()
  return
^bb2:
  \"x.one\"(%b, %b, %b) : (i32, i32, i32) -> ()
  return
}";

/// Merges blocks, and does nothing else.
#[test]
fn blocks_that_differ_in_operands_become_one_with_arguments() {
    let cx = context();
    let mut body = read(&cx, BLOCKS);
    let root = body.root();
    let config = Config { fold: false, merge_constants: false, ..Config::default() };
    let none = Patterns::new(&cx, vec![]);
    let untouched = Config { tidy: Tidy::Unused, ..config.clone() };
    assert!(!run(&cx, &mut body, root, &none, &untouched).changed);
    assert!(run(&cx, &mut body, root, &none, &config).changed);
    // The first and the last operand always get the same, so they share an argument.
    let wanted = "\
func.func @f(%arg0: i1, %arg1: i32, %arg2: i32) {
  cf.cond_br %arg0, ^bb1(%arg1 : i32), ^bb1(%arg2 : i32)
^bb1(%0: i32):  // 2 preds: ^bb0, ^bb0
  \"x.one\"(%0, %arg2, %0) : (i32, i32, i32) -> ()
  return
}
";
    assert_eq!(show(&cx, &body), wanted);
}

/// An argument for which each jump passes the same value is this value.
#[test]
fn an_argument_that_is_always_the_same_goes() {
    let cx = context();
    let mut body = read(
        &cx,
        "func.func @f(%c: i1, %a: i32, %b: i32) -> i32 {
           cf.cond_br %c, ^bb1(%a, %b : i32, i32), ^bb1(%a, %a : i32, i32)
         ^bb1(%x: i32, %y: i32):
           %0 = \"x.two\"(%x, %y) : (i32, i32) -> i32
           return %0 : i32
         }",
    );
    let root = body.root();
    let none = Patterns::new(&cx, vec![]);
    run(&cx, &mut body, root, &none, &Config { fold: false, ..Config::default() });
    let after = show(&cx, &body);
    assert!(after.contains("cf.cond_br %arg0, ^bb1(%arg2 : i32), ^bb1(%arg1 : i32)"), "{after}");
    assert!(after.contains("\"x.two\"(%arg1, %0)"), "{after}");
}

/// Renames an operation.
fn rename(name: &str, from: &str, to: &'static str) -> Pattern {
    Pattern::new(name, from, move |rewriter, op| {
        let name = rewriter.cx.name(to);
        let state = OpState::new(name, rewriter.body.loc(op));
        rewriter.replace_with(op, state);
        Some(())
    })
}

#[test]
fn the_pattern_with_the_greatest_benefit_is_tried_first() {
    let cx = context();
    let last = Pattern::any("any", |rewriter, op| {
        let is_it = rewriter.cx.op_name(rewriter.body.name(op)) == "x.a";
        is_it.then(|| panic!("the others come first"))
    });
    let all = vec![
        last,
        rename("few", "x.a", "x.few").with_benefit(1),
        rename("many", "x.a", "x.many").with_benefit(3),
        rename("later", "x.a", "x.later").with_benefit(3),
    ];
    let mut body = read(&cx, "\"x.a\"() : () -> ()");
    let root = body.root();
    let done = run(&cx, &mut body, root, &Patterns::new(&cx, all), &Config::default());
    assert_eq!(done, Done { changed: true, finished: true });
    assert_eq!(show(&cx, &body), "\"x.many\"() : () -> ()\n");
}

#[test]
fn patterns_that_undo_each_other_come_to_an_end() {
    let cx = context();
    let both = || vec![rename("there", "x.a", "x.b"), rename("back", "x.b", "x.a")];
    let patterns = Patterns::new(&cx, both());
    let work = |config: Config<'_>| {
        let mut body = read(&cx, "\"x.a\"() : () -> ()");
        let root = body.root();
        (run(&cx, &mut body, root, &patterns, &config), show(&cx, &body))
    };
    let unfinished = Done { changed: true, finished: false };
    let config = Config { max_rewrites: Some(3), max_rounds: Some(1), ..Config::default() };
    assert_eq!(work(config), (unfinished, "\"x.b\"() : () -> ()\n".to_owned()));
    // What was there at the start is looked at, but not what replaced it.
    let config = Config { which: Which::Given, max_rounds: Some(1), ..Config::default() };
    assert_eq!(work(config), (unfinished, "\"x.b\"() : () -> ()\n".to_owned()));
    let stop = AtomicBool::new(true);
    let config = Config { stop: Some(&stop), max_rounds: None, ..Config::default() };
    assert_eq!(work(config).1, "\"x.a\"() : () -> ()\n");
}

/// A pattern can end the work, for example because the user wants it.
#[test]
fn a_pattern_can_stop_the_work() {
    static STOP: AtomicBool = AtomicBool::new(false);
    let cx = context();
    let forever = Pattern::new("again", "x.a", |rewriter, op| {
        STOP.store(true, Ordering::Relaxed);
        rewriter.modify(op, |_| {});
        Some(())
    });
    let patterns = Patterns::new(&cx, vec![forever]);
    let mut body = read(&cx, "\"x.a\"() : () -> ()");
    let root = body.root();
    let config = Config { stop: Some(&STOP), max_rounds: None, ..Config::default() };
    let done = run(&cx, &mut body, root, &patterns, &config);
    assert_eq!(done, Done { changed: true, finished: false });
}

// ---- Common subexpressions ----------------------------------------------------------------------

fn without_repetition(text: &str) -> (String, cse::Gone) {
    let cx = context();
    let mut body = read(&cx, text);
    let root = body.root();
    let gone = cse::run(&cx, &mut body, root);
    (show(&cx, &body), gone)
}

/// What one of two branches computes isn't known in the other, nor after them.
#[test]
fn only_what_is_on_each_way_is_known() {
    let (after, gone) = without_repetition(
        "func.func @f(%c: i1, %a: i32) -> i32 {
           %0 = arith.addi %a, %a : i32
           \"x.use\"(%0) : (i32) -> ()
           cf.cond_br %c, ^bb1, ^bb2
         ^bb1:
           %1 = arith.addi %a, %a : i32
           %2 = arith.muli %a, %a : i32
           \"x.use\"(%1, %2) : (i32, i32) -> ()
           cf.br ^bb3
         ^bb2:
           %3 = arith.muli %a, %a : i32
           \"x.use\"(%3) : (i32) -> ()
           cf.br ^bb3
         ^bb3:
           %4 = arith.muli %a, %a : i32
           %5 = arith.addi %a, %a : i32
           %6 = arith.addi %4, %5 : i32
           %7 = arith.subi %a, %a : i32
           return %6 : i32
         }",
    );
    let wanted = "\
func.func @f(%arg0: i1, %arg1: i32) -> i32 {
  %0 = arith.addi %arg1, %arg1 : i32
  \"x.use\"(%0) : (i32) -> ()
  cf.cond_br %arg0, ^bb1, ^bb2
^bb1:  // pred: ^bb0
  %1 = arith.muli %arg1, %arg1 : i32
  \"x.use\"(%0, %1) : (i32, i32) -> ()
  cf.br ^bb3
^bb2:  // pred: ^bb0
  %2 = arith.muli %arg1, %arg1 : i32
  \"x.use\"(%2) : (i32) -> ()
  cf.br ^bb3
^bb3:  // 2 preds: ^bb1, ^bb2
  %3 = arith.muli %arg1, %arg1 : i32
  %4 = arith.addi %3, %0 : i32
  return %4 : i32
}
";
    assert_eq!((after.as_str(), gone), (wanted, cse::Gone { same: 2, dead: 1 }));
}

/// The order of the operands of a sum doesn't matter, but its flags and attributes do.
#[test]
fn operations_are_the_same_if_they_do_the_same() {
    let (after, gone) = without_repetition(
        "func.func @f(%a: i32, %b: i32) -> (i32, i32, i32) {
           %0 = arith.addi %a, %b : i32
           %1 = arith.addi %b, %a : i32
           %2 = arith.addi %a, %b overflow<nsw> : i32
           %3 = arith.addi %a, %b {x} : i32
           \"x.use\"(%0, %1, %3) : (i32, i32, i32) -> ()
           return %0, %1, %2 : i32, i32, i32
         }",
    );
    assert_eq!(gone, cse::Gone { same: 1, dead: 0 });
    assert!(after.contains("\"x.use\"(%0, %0, %2)") && after.contains("return %0, %0, %1"));
}

#[test]
fn what_is_known_outside_is_known_inside() {
    let (after, _) = without_repetition(
        "func.func @f(%a: i32) {
           %0 = arith.addi %a, %a : i32
           \"x.use\"(%0) : (i32) -> ()
           scf.execute_region {
             %1 = arith.addi %a, %a : i32
             \"x.use\"(%1) : (i32) -> ()
             scf.yield
           }
           \"x.region\"() ({
             %2 = arith.addi %a, %a : i32
             \"x.use\"(%2) : (i32) -> ()
           }) : () -> ()
           return
         }",
    );
    // Nobody knows whether the region of an unknown operation may use what is outside.
    assert_eq!(after.matches("arith.addi").count(), 2, "{after}");
    assert!(after.contains("scf.execute_region {\n    \"x.use\"(%0)"), "{after}");
}

/// Where the order of operations means nothing, a use can come before the first one that is kept.
#[test]
fn operations_without_an_order_can_be_the_same_too() {
    let cx = context();
    let mut body = read(
        &cx,
        "%a = \"x.make\"() : () -> i32
         \"x.use\"(%1) : (i32) -> ()
         %0 = arith.addi %a, %a : i32
         %1 = arith.addi %a, %a : i32
         \"x.use\"(%0, %1) : (i32, i32) -> ()",
    );
    let root = body.root();
    let region = body.regions(root)[0];
    let gone = cse::run_region(&cx, &mut body, &mut Silent, region);
    let after = show(&cx, &body);
    assert_eq!((gone.same, after.matches("arith.addi").count()), (1, 1), "{after}");
}
