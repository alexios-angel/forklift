//! Operations, types and attributes that are declared as data. The syntax was checked against what
//! `mlir-opt` 23.1.4 prints for the same formats in MLIR's own dialects.

use forklift_ir::Context;
use forklift_ir::body::Body;
use forklift_ir::declare::{Subject, load};
use forklift_ir::location::Diagnostic;
use forklift_ir::text::{PrintOptions, parse, print_op};
use forklift_ir::verify::verify;

const DIALECT: &str = r##"
name = "toy"
[type_constraint.Int]
summary = "signless integer"
is = "signless"
class = "integer"
[type_constraint.Any]
summary = "any type"
is = "any"
[type_constraint.I1]
summary = "1-bit signless integer"
is = "signless(1)"
type = "i1"
[attr_constraint.Text]
summary = "string attribute"
is = "string"
[attr_constraint.Unit]
summary = "unit attribute"
is = "unit"
[attr_constraint.Mode]
summary = "a mode"
is = "is(toy.mode)"
[attr_constraint.Answer]
summary = "an answer"
is = "interface(Answers)"
[enum.Speed]
summary = "how fast"
cpp = "Speed"
width = 32
cases = { slow = 0, fast = 1 }
is_attribute = true
[enum.Size]
summary = "how big"
cpp = "Size"
width = 32
cases = { "very small" = 0, large = 1 }
[attr.size]
params = { value = "enum Size" }
format = "`<` $value `>`"
[attr.quiet]
params = { level = "int(64)?" }
format = "(`<` $level^ `>`)?"
[attr.note]
params = { a = "int(64)?", b = "int(64)" }
format = "`<` (`a` $a^ `,`)? $b `>`"
[attr.spot]
params = { x = "int(64)", y = "int(64)?" }
format = "`<` struct(params) `>`"
[attr.real]
params = { value = "float" }
format = "`<` $value `>`"
[attr.pair]
params = { a = "int(64)", b = "int(64)", c = "int(64)" }
format = "`<` struct($a, $b) `,` $c `>`"
[attr.lists]
params = { a = "[int(64)]", b = "[int(64)]" }
format = "`<` struct(params) `>`"
[property.Pace]
summary = "a pace"
kind = "enum(Size)"
[attr_constraint.Quiet]
summary = "how quiet"
is = "is(toy.quiet)"
[attr.mode]
summary = "a mode"
params = { value = "enum Speed" }
format = "`<` $value `>`"
[attr.yes]
interfaces = ["Answers"]
[type.box]
summary = "holds a value"
params = { inner = "type", size = "int(64)?" }
format = "`<` $inner (`,` $size^)? `>`"
[op.add]
summary = "adds"
operands = { lhs = "Int", rhs = "Int" }
attributes = { mode = "Mode = #toy.mode<slow>" }
results = { result = "Int" }
traits = ["SameOperandsAndResultType"]
format = "$lhs `,` $rhs (`mode` `` $mode^)? attr-dict `:` type($result)"
[op.less]
summary = "compares"
operands = { lhs = "Int", rhs = "Int" }
results = { result = "I1" }
traits = ["AllTypesMatch(lhs, rhs)"]
format = "$lhs `,` $rhs attr-dict `:` type($lhs)"
[op.call]
summary = "calls"
operands = { args = "Any*" }
attributes = { name = "Text", quiet = "Unit?" }
results = { out = "Any*" }
format = "$name (`quiet` $quiet^)? `(` $args `)` attr-dict `:` functional-type($args, $out)"
[op.maybe]
summary = "has an optional operand"
operands = { arg = "Any?" }
format = "(`with` $arg^ `:` type($arg)):(`empty`)? attr-dict"
[op.many]
summary = "needs two attributes"
attributes = { b = "Text", a = "Text" }
[op.ask]
summary = "has at most one block"
attributes = { answer = "Answer" }
regions = { body = "at most 1" }
traits = ["NoTerminator"]
[op.say]
summary = "begins with an attribute that it can leave out"
attributes = { mode = "Mode?" }
format = "($mode^)? attr-dict"
[op.block]
summary = "has an end that isn't written if it says nothing"
regions = { body = "any" }
traits = ["SingleBlockImplicitTerminator(toy.end)"]
format = "$body attr-dict"
[op.end]
summary = "ends a block"
operands = { args = "Any*" }
traits = ["Terminator", "HasParent(toy.block, toy.hold)"]
format = "attr-dict ($args^ `:` type($args))?"
[op.two]
summary = "has two groups of results"
results = { a = "Any*", b = "Any*" }
traits = ["AttrSizedResultSegments"]
format = "`(` type($a) `)` `and` `(` type($b) `)` attr-dict"
[op.hold]
summary = "has a region"
regions = { body = "any" }
traits = ["NoTerminator"]
format = "$body attr-dict"
[op.wall]
summary = "keeps what is in it apart"
regions = { body = "any" }
traits = ["NoTerminator", "IsolatedFromAbove"]
format = "$body attr-dict"
[op.nail]
summary = "is held, by whatever it is in"
traits = ["HasAncestor(toy.hold)"]
format = "attr-dict"
[op.walk]
summary = "may say how"
properties = { pace = "Pace = 0 : i32" }
format = "(`at` $pace^)? attr-dict"
[op.pick]
summary = "begins with a case that it can leave out"
properties = { pace = "Pace = 0 : i32" }
format = "($pace^)? attr-dict"
[op.hush]
summary = "has an attribute that can say nothing"
attributes = { how = "Quiet" }
format = "$how attr-dict"
[op.jump]
summary = "goes on, or forward"
successors = { on = "next", over = "later*" }
traits = ["Terminator"]
format = "$on (`or` $over^)? attr-dict"
[op.alike]
summary = "gives what it gets"
operands = { args = "Any*" }
results = { out = "Any*" }
traits = ["SameOperandsAndResultType"]
[op.shapes]
summary = "needs something to compare"
operands = { args = "Any*" }
traits = ["SameOperandsShape"]
"##;

fn read(text: &str, generic: bool) -> Result<String, String> {
    let cx = Context::new(vec![load(DIALECT).unwrap()]);
    let all = format!("%0:2 = \"toy.call\"() {{name = \"x\"}} : () -> (i32, i32)\n{text}\n");
    let source = cx.add_source("t", &all);
    let shown = |error: &Diagnostic| {
        let text = error.render(&cx);
        text.lines().filter(|line| line.contains(": error: ")).collect::<Vec<_>>().join("\n")
    };
    let body = parse(&cx, source, 0..all.len()).map_err(|errors| shown(&errors[0]))?;
    verify(&cx, body.op(body.root())).map_err(|error| shown(&error))?;
    let options = PrintOptions { generic, ..PrintOptions::default() };
    let printed = print_op(&cx, body.op(body.root()), &options);
    let is_end = |line: &str| line == "}" || line == "}) : () -> ()";
    let lines = printed.lines().skip(2).take_while(|line| !is_end(line));
    Ok(lines.map(|line| line.strip_prefix("  ").unwrap_or(line)).collect::<Vec<_>>().join("\n"))
}

/// Texts that are printed as they were read.
#[test]
fn formats_come_back() {
    let cases = [
        "%1 = toy.add %0#0, %0#1 : i32",
        "%1 = toy.add %0#0, %0#1 mode<fast> {a = 1 : i32} : i32",
        "%1 = toy.less %0#0, %0#1 : i32",
        "toy.call \"f\"() : () -> ()",
        "%1 = toy.call \"f\" quiet(%0#0, %0#1) : (i32, i32) -> i32",
        "toy.maybe with %0#0 : i32",
        "toy.maybe empty",
        "toy.maybe empty {a}",
        "toy.hold {\n  toy.maybe empty\n}",
        "toy.hold {\n  toy.wall {\n    toy.wall {\n      toy.nail\n    }\n  }\n}",
        "%1 = toy.call \"f\"() : () -> !toy.box<i32>",
        "%1 = toy.call \"f\"() : () -> !toy.box<!toy.box<i32>, 4>",
        "toy.maybe empty {a = #toy.mode<fast>}",
        "toy.say",
        "toy.say <fast> {b}",
        "toy.block {\n}",
        "toy.block {\n  toy.end {b}\n}",
        "toy.block {\n  toy.end %0#0 : i32\n}",
        "%a, %b = toy.two(i32) and(i64)",
        "%a:2, %b = toy.two(i32, i32) and(i64)",
        "%b = toy.two() and(i64)",
        "toy.maybe empty {a = #toy.size<\"very small\">, b = #toy.size<large>}",
        "toy.walk at large {b}",
        "toy.walk {b}",
        "toy.pick large {b}",
        "toy.pick {b}",
        "toy.hush <5>",
        "toy.hush #toy.quiet {b}",
        // MLIR decides on the space after a group as if the group weren't there.
        "toy.maybe empty {a = #toy.note<4>, b = #toy.note<a 3,4>}",
        "toy.maybe empty {a = #toy.spot<x = 1, y = 2>, b = #toy.spot<x = 3>}",
        "toy.maybe empty {a = #toy.pair<a = 1, b = 2, 3>}",
        "toy.maybe empty {a = #toy.real<1.500000e+00>}",
        "toy.maybe empty {a = #toy.lists<a = [1, 2], b = 3, 4>}",
        "toy.hold {\n  toy.jump ^bb1 or ^bb2, ^bb2\n^bb1:  // pred: ^bb0\n  toy.jump ^bb2\n\
         ^bb2:  // 3 preds: ^bb0, ^bb0, ^bb1\n  toy.end\n}",
    ];
    for text in cases {
        assert_eq!(read(text, false).as_deref(), Ok(text));
        let generic = read(text, true).unwrap();
        assert_eq!(read(&generic, false).as_deref(), Ok(text), "through {generic}");
    }
}

#[test]
fn defaults_are_filled_in() {
    let generic = read("%1 = toy.add %0#0, %0#1 : i32", true).unwrap();
    let text = "%1 = \"toy.add\"(%0#0, %0#1) <{mode = #toy.mode<slow>}> : (i32, i32) -> i32";
    assert_eq!(generic, text);
}

/// What is wrong, and the error.
const ERRORS: [(&str, &str); 30] = [
    ("toy.add %0#0 : i32", "2:13: error: expected ','"),
    (
        "%1 = toy.add %0#0, %0#1 : f32",
        "2:27: error: custom op 'toy.add' invalid kind of type specified: expected \
         builtin.integer, but found 'f32'",
    ),
    (
        "%1 = toy.add %0#0, %0#1 : si32",
        "2:14: error: use of value '%0' expects different type than prior uses: 'si32' vs \
         'i32'",
    ),
    (
        "%1 = toy.add %0#0, %0#1 mode <best> : i32",
        "2:31: error: custom op 'toy.add' expected Speed to be one of: slow, fast",
    ),
    ("%1 = toy.add %0#0, %0#1 mode <fast : i32", "2:35: error: expected '>'"),
    (
        "toy.maybe empty {a = #toy.size<tiny>}",
        "2:32: error: expected one of [very small, large] for how big, got: tiny",
    ),
    ("toy.maybe empty {a = #toy.size<1>}", "2:32: error: expected keyword for how big"),
    (
        "toy.maybe empty {a = #toy.spot<>}",
        "2:32: error: expected valid keyword\nt:2:32: error: expected a parameter name in struct",
    ),
    (
        "toy.maybe empty {a = #toy.spot<z = 1>}",
        "2:36: error: duplicate or unknown struct parameter name: z",
    ),
    (
        "toy.maybe empty {a = #toy.spot<x = 1, x = 1>}",
        "2:43: error: duplicate or unknown struct parameter name: x",
    ),
    (
        "toy.maybe empty {a = #toy.spot<y = 1>}",
        "2:37: error: struct is missing required parameter: x",
    ),
    ("toy.maybe empty {a = #toy.pair<b = 1>}", "2:37: error: expected ','"),
    (
        "toy.maybe empty {a = #toy.real<5>}",
        "2:32: error: expected attribute of type 'builtin.float', but found attribute '5 : i64'",
    ),
    (
        "toy.hold {\n  toy.jump ^c\n^b:\n  toy.jump ^c\n^c:\n  toy.end\n}",
        "3:3: error: 'toy.jump' op successor #0 ('on') failed to verify constraint: the \
         fallthrough block (the block immediately following the op's block)",
    ),
    (
        "toy.hold {\n  toy.jump ^b\n^b:\n  toy.jump ^c or ^b\n^c:\n  toy.end\n}",
        "5:3: error: 'toy.jump' op successor #1 ('over') failed to verify constraint: a forward \
         block (a block listed after the op's block)",
    ),
    (
        "\"toy.shapes\"() : () -> ()",
        "2:1: error: 'toy.shapes' op expected 1 or more operands, but found 0",
    ),
    ("\"toy.alike\"(%0#0) : (i32) -> ()", "2:1: error: 'toy.alike' op expected 1 or more results"),
    ("toy.nothing", "2:1: error: custom op 'toy.nothing' is unknown"),
    ("toy.maybe empty {a = !toy.bag<i32>}", "2:27: error: unknown  type `bag` in dialect `toy`"),
    (
        "toy.maybe empty {a = #toy.mood<fast>}",
        "2:27: error: unknown attribute `mood` in dialect `toy`",
    ),
    ("\"toy.call\"() : () -> ()", "2:1: error: 'toy.call' op requires attribute 'name'"),
    ("\"toy.many\"() : () -> ()", "2:1: error: 'toy.many' op requires attribute 'a'"),
    (
        "\"toy.call\"() {name = 1 : i32} : () -> ()",
        "2:1: error: 'toy.call' op attribute 'name' failed to satisfy constraint: \
         string attribute",
    ),
    ("\"toy.hold\"() : () -> ()", "2:1: error: 'toy.hold' op requires one region"),
    ("toy.end", "2:1: error: 'toy.end' op expects parent op to be one of 'toy.block, toy.hold'"),
    ("toy.wall {\n toy.nail\n}", "3:2: error: 'toy.nail' op expects ancestor op 'toy.hold'"),
    (
        "\"toy.ask\"() ({\n^a:\n}) {answer = 1 : i32} : () -> ()",
        "2:1: error: 'toy.ask' op attribute 'answer' failed to satisfy constraint: an answer",
    ),
    (
        "\"toy.ask\"() ({\n  toy.maybe empty\n^a:\n}) {answer = #toy.yes} : () -> ()",
        "2:1: error: 'toy.ask' op region #0 ('body') failed to verify constraint: region with \
         at most 1 blocks",
    ),
    (
        "\"toy.maybe\"(%0#0, %0#1) : (i32, i32) -> ()",
        "2:1: error: 'toy.maybe' op operand group starting at #0 requires 0 or 1 element, \
         but found 2",
    ),
    (
        "%1 = \"toy.less\"(%0#0, %0#1) : (i32, i32) -> i32",
        "2:6: error: 'toy.less' op result #0 must be 1-bit signless integer, but got 'i32'",
    ),
];

#[test]
fn errors_name_the_place() {
    let wrong = ERRORS.iter().filter_map(|&(text, error)| {
        let got = read(text, false);
        (got != Err(format!("t:{error}")))
            .then(|| format!("{text}\n  want {error}\n  got {got:?}\n"))
    });
    assert_eq!(wrong.collect::<String>(), "");
}

/// Two dialects that declare the same names, each in a context of its own over one store.
#[test]
fn contexts_that_share_what_is_stored_keep_their_own_names() {
    let one = "name = 'pair'\n[op.make]\nresults = { value = 'Any' }\n\
               format = 'attr-dict `:` type($value)'\n[attr.unit]\n\
               [type_constraint.Any]\nsummary = 'any type'\nis = 'any'\n";
    let two = "name = 'pair'\n[op.make]\nformat = '`nothing` attr-dict'\n[attr.unit]\n";
    let first = Context::new(vec![load(one).unwrap()]);
    let mut second = first.beside();
    second.load(load(two).unwrap());
    assert!(second.dialect("builtin").is_none(), "only what was loaded is known");
    second.know_op(first.name("builtin.module"));
    let read = |cx: &Context, text: &str| {
        let source = cx.add_source("a.mlir", text);
        parse(cx, source, 0..text.len())
    };
    let show =
        |cx: &Context, body: &Body| print_op(cx, body.op(body.root()), &PrintOptions::default());
    let body = read(&first, "%0 = pair.make : i32").unwrap();
    let other = read(&second, "pair.make nothing").unwrap();
    assert!(read(&first, "pair.make nothing").is_err());
    // Each operation keeps its declaration, whichever context looks at it.
    assert!(show(&second, &body).contains("%0 = pair.make : i32"));
    assert!(show(&first, &other).contains("pair.make nothing"));
    assert_ne!(first.name("pair.make"), second.name("pair.make"));
    assert_ne!(first.attr_number("pair", "unit"), second.attr_number("pair", "unit"));
    assert_eq!(first.str("a"), second.str("a"));
}

const NAMED: &str = r##"
name = "named"
[type.long]
params = { inner = "type" }
format = "`<` $inner `>`"
alias = true
[attr.typed]
params = { value = "int(64)", type = "type = none" }
typed_by = "type"
format = "`<` $value `>`"
[attr.pair]
params = { a = "attr", b = "type" }
format = "`<` $a `,` $b `>`"
[attr.two]
params = { a = "#named.one", b = "#named.typed" }
format = "`<` $a `,` $b `>`"
[attr.one]
params = { value = "int(64)" }
format = "`<` $value `>`"
alias = true
"##;

/// A dialect can name what it declares, and what others do. What is inside a declared attribute
/// gets its name too, and comes before what uses it.
#[test]
fn dialects_give_short_names() {
    let mut dialect = load(NAMED).unwrap();
    dialect.short_name = Some(|cx, subject| match subject {
        Subject::Attr(attr) => cx.as_str(attr)?.strip_prefix("call me ").map(str::to_owned),
        Subject::Type(_) => None,
    });
    let cx = Context::new(vec![dialect]).with_unregistered(true);
    // Of two that are equally deep, the type comes first, as in MLIR.
    let text = "\
!long = !named.long<i32>
#map = affine_map<(d0) -> (d0)>
#me = \"call me me\"
#one = #named.one<1>
module {
  \"x\"() {a = #me, b = #named.typed<1>, c = #named.typed<2> : i8} : () -> ()
  %0 = \"x\"() {d = #named.pair<#map, !long>} : () -> !long
  \"x\"() {e = #named.two<#one, <2>>} : () -> ()
}
";
    let source = cx.add_source("t", text);
    let body = parse(&cx, source, 0..text.len()).unwrap();
    assert_eq!(print_op(&cx, body.op(body.root()), &PrintOptions::default()), text);
}

const NAMES: &str = r#"
name = "called"
[type.cat]
[op.names]
regions = { body = "any" }
[op.stop]
traits = ["Terminator"]
[op.makes]
results = { out = "Any*" }
[type_constraint.Any]
summary = "any type"
is = "any"
"#;

/// An operation can name what is in its regions, and a type its values. Neither is in the generic
/// form. The arguments of all blocks get their names first, so their numbers come first too.
#[test]
fn operations_and_types_give_names() {
    let mut dialect = load(NAMES).unwrap();
    dialect.type_mut("cat").value_name = Some("tom".to_owned());
    let interfaces = &mut dialect.op_mut("names").interfaces;
    interfaces.block_name = Some(|number| format!("part{number}"));
    interfaces.argument_names = Some(|_, op, region, set| {
        let args = op.body.region_blocks(region).flat_map(|block| op.body.args(block));
        args.skip(1).for_each(|&arg| set(arg, "it"));
    });
    let cx = Context::new(vec![dialect]);
    let text = "\
module {
  %tom = \"called.makes\"() : () -> !called.cat
  %0:2 = \"called.makes\"() : () -> (!called.cat, i32)
  \"called.names\"() ({
  ^part0(%arg0: i32, %it: !called.cat):
    %tom_1 = \"called.makes\"() : () -> !called.cat
    \"called.stop\"() : () -> ()
  ^part1(%it_0: i32):  // no predecessors
    \"called.stop\"() : () -> ()
  }) : () -> ()
}
";
    let source = cx.add_source("t", text);
    let body = parse(&cx, source, 0..text.len()).unwrap();
    let show = |generic| {
        let options = PrintOptions { generic, ..PrintOptions::default() };
        print_op(&cx, body.op(body.root()), &options)
    };
    assert_eq!(show(false), text);
    assert!(show(true).contains("^bb0(%arg0: i32, %arg1: !called.cat):"), "{}", show(true));
}
