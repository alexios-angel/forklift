//! Changes to single operations and functions that passes are made of: copies, new names, other
//! arguments, and what counts as equal.

use forklift_ir::Context;
use forklift_ir::body::{Body, Mapping, OpId, Place};
use forklift_ir::data::{Attr, AttrData, Type};
use forklift_ir::declare::Effect;
use forklift_ir::effects::{MEMORY, Resource, Touch};
use forklift_ir::equal::{Also, is_equal_in};
use forklift_ir::function::{Part, set_arguments, set_results};
use forklift_ir::location::Loc;
use forklift_ir::replace::{Item, Replacer};
use forklift_ir::symbol::rename;
use forklift_ir::text::{PrintOptions, parse, print_op};
use forklift_ir::verify::verify;

fn context() -> Context {
    let dialects = vec![forklift_arith::dialect(), forklift_func::dialect()];
    Context::new(dialects).with_unregistered(true)
}

fn read(cx: &Context, text: &str) -> Body {
    let source = cx.add_source("t", text);
    parse(cx, source, 0..text.len()).unwrap_or_else(|errors| panic!("{}", errors[0].render(cx)))
}

/// The lines of a right module, without the module itself and without spaces around them.
fn lines(cx: &Context, body: &Body) -> Vec<String> {
    let root = body.op(body.root());
    verify(cx, root).unwrap_or_else(|error| panic!("{}", error.render(cx)));
    let text = print_op(cx, root, &PrintOptions::default());
    let lines: Vec<_> = text.lines().map(|line| line.trim().to_owned()).collect();
    lines[1..lines.len() - 1].to_vec()
}

fn top(body: &Body) -> Vec<OpId> {
    body.ops_inside(body.regions(body.root())[0])
}

/// The argument stands for the first result in the copy, and the first result has a copy too.
#[test]
fn a_copied_operand_is_replaced_once() {
    let cx = context();
    let text = "
func.func @f(%a: i32) {
  %0 = \"x.outer\"(%a) ({
    \"x.inner\"(%a) : (i32) -> ()
  }) : (i32) -> i32
  return
}";
    let mut body = read(&cx, text);
    let function = top(&body)[0];
    let inner = body.child_mut(function).expect("a function has a body of its own");
    let entry = inner.entry(inner.regions(inner.root())[0]).unwrap();
    let outer = inner.first_op(entry).unwrap();
    let mut map = Mapping::default();
    map.values.insert(inner.args(entry)[0], inner.result(outer, 0));
    let copy = inner.copy_op(None, outer, &mut map);
    inner.put(copy, Place::After(outer));
    assert_eq!(
        lines(&cx, &body)[4..7],
        ["%1 = \"x.outer\"(%0) ({", "\"x.inner\"(%0) : (i32) -> ()", "}) : (i32) -> i32"]
    );
}

/// In a module, an operation may use what is made further down, also from inside.
#[test]
fn a_copy_uses_copies_of_what_comes_later() {
    let cx = context();
    let text = "
\"x.graph\"() ({
  \"x.outer\"(%later) ({
    \"x.inner\"(%later) : (i32) -> ()
  }) : (i32) -> ()
  %later = \"x.make\"() : () -> i32
}) : () -> ()";
    let mut body = read(&cx, text);
    let graph = top(&body)[0];
    let copy = body.copy_op(None, graph, &mut Mapping::default());
    let made = body.ops_inside(body.regions(copy)[0]);
    let [outer, inner, make] = made[..] else { panic!("three operations") };
    assert_eq!(body.operand(outer, 0), body.result(make, 0));
    assert_eq!(body.operand(inner, 0), body.result(make, 0));
}

#[test]
fn a_new_name_reaches_all_references() {
    let cx = context();
    let text = "
module @m {
  func.func private @old()
  func.func private @other() attributes {x.at = @old}
}
func.func @old() {
  func.call @old() : () -> ()
  \"x.use\"() {all = [@m::@old, @m::@other, @old]} : () -> ()
  return
}";
    let mut body = read(&cx, text);
    let root = body.root();
    rename(&cx, &mut body, root, &[cx.str("m"), cx.str("old")], "new");
    let wanted = [
        "module @m {",
        "func.func private @new()",
        "func.func private @other() attributes {x.at = @new}",
        "}",
        "func.func @old() {",
        "call @old() : () -> ()",
        "\"x.use\"() {all = [@m::@new, @m::@other, @old]} : () -> ()",
        "return",
        "}",
    ];
    assert_eq!(lines(&cx, &body), wanted);
    rename(&cx, &mut body, root, &[cx.str("old")], "g");
    assert_eq!(lines(&cx, &body)[4..6], ["func.func @g() {", "call @g() : () -> ()"]);
}

#[test]
fn functions_get_other_arguments_and_results() {
    let cx = context();
    let text = "
func.func @f(%a: i32, %b: i64 {x.b}) {
  \"x.use\"(%b) : (i64) -> ()
  return
}
func.func private @g(i32, i64) -> (f32, f64 {x.r})";
    let mut body = read(&cx, text);
    let [f, g] = top(&body)[..] else { panic!("two functions") };
    let new = Part::New { ty: Type::INDEX, attrs: Attr::EMPTY, loc: Loc::UNKNOWN };
    set_arguments(&cx, &mut body, f, &[new, Part::Kept(1)]).unwrap();
    set_arguments(&cx, &mut body, g, &[]).unwrap();
    set_results(&cx, &mut body, g, &[Part::Kept(1), new]).unwrap();
    let after = lines(&cx, &body);
    assert_eq!(after[0], "func.func @f(%arg0: index, %arg1: i64 {x.b}) {");
    assert_eq!(after[1], "\"x.use\"(%arg1) : (i64) -> ()");
    assert_eq!(after[4], "func.func private @g() -> (f64 {x.r}, index)");
}

#[test]
fn equal_can_mean_more() {
    let cx = context();
    let text = "
%a, %b = \"x.make\"() : () -> (i32, i32)
%0 = arith.addi %a, %b : i32
%1 = arith.addi %b, %a : i32
%2 = arith.addi %a, %b : i32";
    let body = read(&cx, text);
    let [_, first, swapped, same] = top(&body)[..] else { panic!("four operations") };
    let equal = |other, places, operand_order| {
        is_equal_in(&cx, &body, first, other, Also { places, operand_order })
    };
    assert!(equal(swapped, false, false));
    assert!(!equal(swapped, false, true));
    assert!(equal(same, false, true));
    assert!(!equal(same, true, false), "it stands elsewhere");
    assert!(equal(first, true, true));
}

#[test]
fn attributes_are_changed_at_any_depth() {
    let cx = context();
    let one = cx.string("one");
    let two = cx.string("two");
    let change = |item: Item| (item == Item::Attr(one)).then_some(Item::Attr(two));
    let mut replacer = Replacer::new(&cx, &change);
    let old = cx.array(&[cx.array(&[one]), Attr::UNIT]);
    assert_eq!(replacer.attr(old), cx.array(&[cx.array(&[two]), Attr::UNIT]));
    assert!(matches!(cx.attr_data(replacer.attr(Attr::UNIT)), AttrData::Unit));
}

#[test]
fn kinds_of_memory_meet_only_if_one_is_part_of_the_other() {
    static PART: Resource = Resource { name: "Part", parent: Some(&MEMORY), is_addressable: true };
    static FILES: Resource = Resource { name: "Files", parent: None, is_addressable: false };
    static LINKS: Resource =
        Resource { name: "Links", parent: Some(&MEMORY), is_addressable: false };
    let write = |resource| Touch { resource, ..Touch::new(Effect::Write) };
    assert!(write(&PART).may_meet(&write(&MEMORY)));
    assert!(write(&MEMORY).may_meet(&write(&PART)));
    assert!(!write(&FILES).may_meet(&write(&MEMORY)));
    assert!(write(&LINKS).may_meet(&write(&MEMORY)));
    let cx = context();
    let body = read(&cx, "%a = \"x.make\"() : () -> i32");
    let pointer = Touch::on(Effect::Read, body.result(top(&body)[0], 0));
    assert!(pointer.may_meet(&write(&MEMORY)));
    assert!(!pointer.may_meet(&write(&LINKS)), "no pointer leads there");
}
