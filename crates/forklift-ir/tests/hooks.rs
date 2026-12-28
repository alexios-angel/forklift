//! What a dialect writes by hand: checks, readers and printers.

use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

use forklift_ir::Context;
use forklift_ir::body::{Body, OpId, OpRef, OpState};
use forklift_ir::data::{Attr, Str, Type};
use forklift_ir::declare::load;
use forklift_ir::dialect::{AttrPlace, Dialect, OpDef, Trait};
use forklift_ir::interfaces::Next::{After, Region};
use forklift_ir::interfaces::{RegionBranch, RegionEnd};
use forklift_ir::location::{Checked, Diagnostic, Loc, Severity};
use forklift_ir::text::{Argument, OpReader, ParsedOp, PrintOptions, Printer, parse, print_op};
use forklift_ir::verify::verify;

const DIALECT: &str = r#"
name = "own"
[type_constraint.Any]
summary = "any type"
is = "any"
[attr.sizes]
params = { sizes = "attr" }
[attr.ref]
params = { name = "attr(symbol)" }
format = "`<` $name `>`"
[op.wrap]
results = { out = "Any*" }
regions = { body = "any" }
[op.end]
operands = { args = "Any*" }
traits = ["Terminator"]
[op.named]
attributes = { names = "Names" }
results = { out = "Any*" }
[attr_constraint.Names]
summary = "names"
is = "array"
[op.rest]
operands = { args = "Any*" }
results = { out = "Any*" }
[op.inside]
operands = { arg = "Any" }
regions = { body = "any" }
traits = ["IsolatedFromAbove", "NoTerminator"]
[op.made]
operands = { args = "Any*" }
regions = { body = "any*" }
[op.widen]
operands = { arg = "Any" }
results = { out = "Any" }
regions = { body = "any" }
"#;

/// ` wraps "an.operation"() : () -> ()`, which gives the results and says where it is.
fn read_wrap(r: &mut OpReader<'_>, op: &mut ParsedOp) -> Checked {
    r.text.literal("wraps")?;
    let region = r.body().new_region();
    let block = r.body().append_block(region);
    let inner = r.generic_op_in(block)?;
    op.results.extend(r.body().op(inner).result_types());
    op.loc = Some(r.body().loc(inner));
    op.regions.push(region);
    r.ensure_end(region, "own.end");
    Ok(())
}

fn write_wrap<'a>(p: &mut Printer<'a>, op: OpRef<'a>) {
    let first = op.body.entry(op.regions()[0]).and_then(|block| op.body.first_op(block));
    let inner = op.body.op(first.expect("a reader puts one there"));
    p.text(" wraps ");
    p.quoted(p.context().op_name(inner.name()));
    p.generic_op(inner);
}

/// Nothing but the names before it says how many results there are.
fn read_named(r: &mut OpReader<'_>, op: &mut ParsedOp) -> Checked {
    let cx = r.text.context();
    let names = r.result_names().take(9).map(|name| cx.string(name)).collect::<Vec<_>>();
    op.results.extend(names.iter().map(|_| Type::I32));
    op.attrs.push((cx.str("names"), cx.array(&names)));
    Ok(())
}

/// ` a then ` and what the generic form has after the operands.
fn read_rest(r: &mut OpReader<'_>, op: &mut ParsedOp) -> Checked {
    let operands = r.operands()?;
    r.text.literal("then")?;
    r.generic_from_here(&operands, op)
}

fn write_rest<'a>(p: &mut Printer<'a>, op: OpRef<'a>) {
    p.text(" ");
    p.values(op.operands());
    p.text(" then : ");
    p.function_type(op.operand_types(), op.result_types());
}

/// ` %x {...}`, where the argument inside has the operand's name.
fn read_inside(r: &mut OpReader<'_>, op: &mut ParsedOp) -> Checked {
    let operand = r.operand()?;
    op.operands.push(r.resolve(operand, Type::I32)?);
    op.regions.push(r.region_with(&[Argument::new(operand, Type::I32, None)], true)?);
    Ok(())
}

fn write_inside<'a>(p: &mut Printer<'a>, op: OpRef<'a>) {
    let region = op.regions()[0];
    p.text(" ");
    p.values(op.operands());
    p.shadow(op.body.args(op.body.entry(region).expect("it has a block")), op.operands());
    p.text(" ");
    p.region(region, false, true, false);
}

/// ` %x {...}`. The reader makes the operation itself, and `apart` gives it a body of its own.
fn make_made(r: &mut OpReader<'_>) -> Checked<OpId> {
    let is_apart = r.text.accept("apart");
    let mut state = OpState::new(r.text.context().name("own.made"), Loc::UNKNOWN);
    if !is_apart {
        let operand = r.operand()?;
        state.operands.push(r.resolve(operand, Type::I32)?);
        state.regions.push(r.region(false)?);
        return Ok(r.body().create(state));
    }
    let mut own = Body::default();
    own.create(state);
    Ok(r.body().create_stub(Arc::new(own)))
}

fn write_made<'a>(p: &mut Printer<'a>, op: OpRef<'a>) {
    p.text(" ");
    match op.regions() {
        [] => p.text("apart"),
        &[region, ..] => {
            p.values(op.operands());
            p.text(" ");
            p.region(region, true, true, true);
        }
    }
}

fn no_bad_names(cx: &Context, op: OpRef<'_>, place: AttrPlace, (name, _): (Str, Attr)) -> Checked {
    assert_eq!(place, AttrPlace::Operation);
    if cx.text(name) == "own.bad" { Err(op.op_error(cx, "has a bad attribute")) } else { Ok(()) }
}

/// Integers of any width can go from one place to another.
const WIDEN: RegionBranch = RegionBranch {
    entry: |_, _, _| vec![Region(0)],
    onward: |_, _, _| vec![After],
    operands: |_, op, _| 0..op.operands().len(),
    inputs: |_, op, next| match next {
        After => op.results().collect(),
        Region(_) => op.body.args(op.body.entry(op.regions()[0]).unwrap()).to_vec(),
    },
    fits: |cx, from, to| cx.width(from).is_some() && cx.width(to).is_some(),
    once: false,
};

fn dialect() -> Dialect {
    let mut dialect = load(DIALECT).unwrap();
    dialect.check_attr = Some(no_bad_names);
    let sizes = dialect.attr_mut("sizes");
    sizes.parse = Some(Arc::new(|r, _| {
        r.literal("<")?;
        let sizes = r.context().i64_array(&r.sizes()?);
        r.literal(">")?;
        Ok(Box::new([Some(sizes)]))
    }));
    sizes.print = Some(Arc::new(|p, params| {
        p.text("<");
        p.sizes(&p.context().as_ints(params[0].unwrap()).unwrap());
        p.text(">");
    }));
    sizes.verify = Some(Arc::new(|cx, params| {
        let count = cx.as_ints(params[0].unwrap()).unwrap().len();
        if count < 3 { Ok(()) } else { Err(format!("{count} sizes are too many")) }
    }));
    dialect.attr_mut("ref").symbol_uses = Some(|cx, op, params, symbols| {
        let name = params[0].unwrap();
        let message = format!("names {}, which isn't here", cx.show_attr(name));
        symbols.find(cx, name).map(drop).ok_or_else(|| op.op_error(cx, &message))
    });
    dialect.add_syntax(&[
        ("wrap", read_wrap, write_wrap),
        ("named", read_named, |_, _| ()),
        ("rest", read_rest, write_rest),
        ("inside", read_inside, write_inside),
    ]);
    let made = dialect.op_mut("made");
    made.make = Some(Arc::new(make_made));
    made.print = Some(Arc::new(write_made));
    let named = dialect.op_mut("named");
    named.interfaces.result_names = Some(|cx, op, set| {
        let names = cx.as_array(op.attr(cx, "names").unwrap()).unwrap();
        op.results().zip(names).for_each(|(result, &name)| set(result, cx.as_str(name).unwrap()));
    });
    named.verify = Some(Arc::new(|cx, op| {
        cx.remark(*Diagnostic::new(Severity::Remark, op.loc(), "seen"));
        Ok(())
    }));
    let traits = vec![Trait::Terminator, Trait::NoRegionArguments];
    dialect.ops.push(OpDef { name: "own.stop".to_owned(), traits, ..OpDef::default() });
    dialect.op_mut("widen").interfaces.region_branch = Some(WIDEN);
    dialect.op_mut("end").interfaces.region_end = Some(RegionEnd::all());
    dialect
}

/// Reads a text, checks it and writes it again. What comes back are the text, the text with the
/// locations, and the remarks.
fn read(text: &str) -> Result<[String; 3], String> {
    let cx = Context::new(vec![dialect()]).with_unregistered(true);
    let source = cx.add_source("t", text);
    let shown = |error: &Diagnostic| error.render(&cx).lines().next().unwrap_or("").to_owned();
    let body = parse(&cx, source, 0..text.len()).map_err(|errors| shown(&errors[0]))?;
    verify(&cx, body.op(body.root())).map_err(|error| shown(&error))?;
    let print = |locations| {
        let options = PrintOptions { locations, ..PrintOptions::default() };
        print_op(&cx, body.op(body.root()), &options)
    };
    Ok([print(false), print(true), cx.take_remarks().iter().map(shown).collect()])
}

#[test]
fn own_syntax_comes_back() {
    let text = "\
module {
  %a, %b = own.named
  %0 = own.wrap wraps \"any.thing\"(%a) : (i32) -> i64
  own.rest %a, %b then : (i32, i32) -> ()
  own.inside %b {
    \"any.use\"(%b) : (i32) -> ()
  }
  own.made %a {
    \"any.use\"(%b) : (i32) -> ()
  }
  own.made apart
  \"any.thing\"() {a = #own.sizes<4x?>, b = #own.sizes<>} : () -> ()
  %1 = \"own.widen\"(%0) ({
  ^bb0(%arg0: i8):
    \"own.end\"(%arg0) : (i8) -> ()
  }) : (i64) -> i16
}
";
    let [printed, with_locations, remarks] = read(text).unwrap();
    assert_eq!(printed, text);
    assert_eq!(remarks, "t:2:12: remark: seen", "printing checks again, but says nothing");
    // The operation is where the one that it wraps is. The last is where its name was.
    let parts = [
        "-> i64 loc(#loc2)\n",
        "#loc2 = loc(\"t\":3:23)\n",
        "own.made apart loc(#loc8)\n",
        "#loc8 = loc(\"t\":11:3)\n",
    ];
    for part in parts {
        assert!(with_locations.contains(part), "{with_locations}");
    }
}

/// A message about an argument says which block has it.
#[test]
fn an_argument_out_of_reach_is_named_by_its_block() {
    let text = "\
\"own.made\"() ({
  \"x.br\"()[^bb1, ^bb2] : () -> ()
^bb1(%x: i32):
  \"own.end\"() : () -> ()
^bb2:
  \"own.end\"(%x) : (i32) -> ()
}) : () -> ()
";
    let cx = Context::new(vec![dialect()]).with_unregistered(true);
    let source = cx.add_source("t", text);
    let body = parse(&cx, source, 0..text.len()).expect("right syntax");
    let error = verify(&cx, body.op(body.root())).expect_err("no way to the argument").render(&cx);
    let note = "operand defined as a block argument (block #1 in the same region)";
    assert!(error.contains("does not dominate this use") && error.contains(note), "{error}");
}

/// An operation whose syntax and checks another language has. It counts how often it is written.
fn foreign(written: &Arc<AtomicUsize>) -> Dialect {
    let written = Arc::clone(written);
    let kind = OpDef {
        name: "far.away".to_owned(),
        properties: vec!["p".to_owned()],
        defaults: vec![("p".to_owned(), Attr::TRUE), ("q".to_owned(), Attr::UNIT)],
        print: Some(Arc::new(move |p, _| {
            written.fetch_add(1, Ordering::Relaxed);
            p.text(" !");
        })),
        print_is_foreign: true,
        ..OpDef::default()
    };
    Dialect { name: "far".to_owned(), ops: vec![kind], ..Dialect::default() }
}

#[test]
fn a_foreign_syntax_is_asked_once_and_about_wrong_operations_too() {
    let written = Arc::default();
    let cx = Context::new(vec![dialect(), foreign(&written)]).with_unregistered(true);
    // The operation with the jump is no terminator, and the last one lacks its region.
    let text = "\"any.thing\"() ({\n  \"far.away\"()[^a] {q = false} : () -> ()\n^a:\n  \
                \"own.rest\"() : () -> ()\n  \"own.wrap\"() : () -> ()\n}) : () -> ()";
    let source = cx.add_source("t", text);
    let body = parse(&cx, source, 0..text.len()).unwrap();
    assert!(verify(&cx, body.op(body.root())).is_err());
    let print = |keep_syntax_of_right_ones| {
        let options = PrintOptions { keep_syntax_of_right_ones, ..PrintOptions::default() };
        print_op(&cx, body.op(body.root()), &options)
    };
    let all_generic = print(false);
    assert!(all_generic.contains("\"far.away\"()[^bb1] <{p = true}> {q = false} : () -> ()"));
    assert!(all_generic.contains("\"own.rest\"() : () -> ()"));
    assert_eq!(written.load(Ordering::Relaxed), 0);
    let kept = print(true);
    for part in ["  far.away !\n", "  own.rest  then : () -> ()\n", "  \"own.wrap\"() : () -> ()\n"]
    {
        assert!(kept.contains(part), "{kept}");
    }
    assert_eq!(written.load(Ordering::Relaxed), 1);
}

#[test]
fn what_is_missing_gets_its_default_among_its_own_kind() {
    let cx = Context::new(vec![foreign(&Arc::default())]);
    let kind = cx.name("far.away");
    let (properties, others) = cx.split_attrs(kind, Attr::EMPTY);
    assert_eq!(cx.show_attr(properties.unwrap()), "{p = true}");
    assert_eq!(cx.show_attr(others), "{q}");
    let given = cx.dict(vec![(cx.str("p"), Attr::FALSE), (cx.str("q"), Attr::FALSE)]);
    let (properties, others) = cx.split_attrs(kind, given);
    assert_eq!(cx.show_attr(properties.unwrap()), "{p = false}");
    assert_eq!(cx.show_attr(others), "{q = false}");
}

#[test]
fn own_checks_are_asked() {
    let cases = [
        ("\"any.op\"() {own.bad} : () -> ()", "t:1:1: error: 'any.op' op has a bad attribute"),
        ("\"any.op\"() {a = #own.sizes<1x2x3>} : () -> ()", "t:1:27: error: 3 sizes are too many"),
        (
            "\"any.op\"() {a = #own.ref<@b>} : () -> ()",
            "t:1:1: error: 'any.op' op names @b, which isn't here",
        ),
        // One that says nothing but its traits.
        (
            "\"own.stop\"() : () -> ()\n\"any.op\"() : () -> ()",
            "t:1:1: error: 'own.stop' op must be the last operation in the parent block",
        ),
        (
            "\"own.stop\"() ({\n^a(%0: i32):\n}) : () -> ()",
            "t:1:1: error: 'own.stop' op region should have no arguments",
        ),
    ];
    for (text, error) in cases {
        assert_eq!(read(text), Err(error.to_owned()));
    }
}
