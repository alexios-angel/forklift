//! Reading, checking and printing whole modules.

use forklift_ir::Context;
use forklift_ir::body::{Body, OpId, OpState, Place, RegionId, ValueId};
use forklift_ir::data::{Attr, Type};
use forklift_ir::dominance::Dominance;
use forklift_ir::float::FloatKind;
use forklift_ir::location::Loc;
use forklift_ir::text::{Named, OpReader, PrintOptions, parse, print_op, print_part};
use forklift_ir::verify::verify;
use proptest::prelude::*;

fn context() -> Context {
    Context::new(Vec::new()).with_unregistered(true)
}

fn read(cx: &Context, text: &str) -> Result<Body, String> {
    let source = cx.add_source("t", text);
    let shown = |error: &forklift_ir::location::Diagnostic| {
        let mut lines = error.render(cx);
        lines.retain(|c| c != '^');
        lines.lines().next().unwrap_or_default().to_owned()
    };
    let body = parse(cx, source, 0..text.len()).map_err(|errors| shown(&errors[0]))?;
    verify(cx, body.op(body.root())).map_err(|error| shown(&error))?;
    Ok(body)
}

fn generic(cx: &Context, body: &Body) -> String {
    let options = PrintOptions { generic: true, locations: true, ..PrintOptions::default() };
    print_op(cx, body.op(body.root()), &options)
}

#[test]
fn everything_comes_back() {
    let cx = context();
    let text = include_str!("data/generic.mlir");
    let body = read(&cx, text).expect("a module that is right");
    assert_eq!(generic(&cx, &body), text);
}

/// Two modules in a module, each with blocks, arguments and several results.
fn nested_modules() -> String {
    let inner = "\"builtin.module\"() ({\n  %0:2 = \"a.b\"() ({\n  ^bb0(%arg0: i1):\n    \
                 \"a.c\"(%arg0)[^bb1] : (i1) -> ()\n  ^bb1:  // pred: ^bb0\n    \"a.d\"() : () -> \
                 ()\n  }) : () -> (i1, i2)\n  \"a.e\"(%0#1, %0#0) : (i2, i1) -> ()\n}) : () -> ()\n";
    format!("\"builtin.module\"() ({{\n{inner}{inner}}}) : () -> ()\n")
}

#[test]
fn a_body_that_took_in_others_reads_the_same() {
    let cx = context();
    let show = |body: &Body, op| {
        print_op(&cx, body.op(op), &PrintOptions { generic: true, ..PrintOptions::default() })
    };
    let apart = read(&cx, &nested_modules()).unwrap();
    let expected = show(&apart, apart.root());
    assert_eq!(expected.matches("^bb1:  // pred: ^bb0").count(), 2, "{expected}");

    let mut body =
        read(&cx, "\"a.b\"() ({\n^bb0(%x: i1):\n  \"a.c\"(%x) : (i1) -> ()\n}) : () -> ()")
            .unwrap();
    let before = show(&body, body.root());
    let root = body.absorb(apart).op(body.root());
    let stubs: Vec<OpId> = body.stubs().collect();
    assert_eq!(stubs.len(), 2);
    for stub in stubs {
        body.absorb_child(stub).expect("a stub");
    }
    verify(&cx, body.op(root)).unwrap();
    assert_eq!(show(&body, root), expected);
    assert_eq!(show(&body, body.root()), before, "what was there is as it was");
}

#[test]
fn names_that_a_body_keeps_are_printed() {
    let cx = context();
    let text = "%0:3 = \"a.b\"() : () -> (i1, i1, i1)\n%1 = \"a.c\"() ({\n^bb0(%arg0: i1):\n  \
                \"a.d\"(%0#0, %0#1, %0#2, %arg0) : (i1, i1, i1, i1) -> ()\n}) : () -> i1\n";
    let mut body = read(&cx, text).unwrap();
    let only_block = |body: &Body, op| body.entry(body.regions(op)[0]).unwrap();
    let ops: Vec<OpId> = body.block_ops(only_block(&body, body.root())).collect();
    let arg = body.args(only_block(&body, ops[1]))[0];
    for (value, name) in [(body.result(ops[0], 1), "x"), (body.result(ops[1], 0), "y"), (arg, "x")]
    {
        body.set_value_name(value, Some(cx.str(name)));
    }
    let shown = generic(&cx, &body);
    for part in
        ["%0, %x:2 = \"a.b\"()", "%y = \"a.c\"()", "^bb0(%x_0: i1", "(%0, %x#0, %x#1, %x_0)"]
    {
        assert!(shown.contains(part), "{part} in {shown}");
    }
}

#[test]
fn blocks_keep_the_names_they_are_given() {
    let cx = context();
    let text = "\"a.b\"() ({\n  \"a.c\"()[^bb1, ^bb2] : () -> ()\n^bb1:\n  \"a.d\"() : () -> ()\n\
                ^bb2:\n  \"a.d\"() : () -> ()\n}) : () -> ()";
    let mut body = read(&cx, text).unwrap();
    let op = body.first_op(body.entry(body.regions(body.root())[0]).unwrap()).unwrap();
    let blocks: Vec<_> = body.region_blocks(body.regions(op)[0]).collect();
    for block in &blocks[1..] {
        body.set_block_name(*block, Some(cx.str("next")));
    }
    let shown = generic(&cx, &body);
    for part in ["()[^next, ^next_1]", "^next:  // pred: ^bb0", "^next_1:  // pred: ^bb0"] {
        assert!(shown.contains(part), "{part} in {shown}");
    }
}

#[test]
fn a_value_of_an_operation_in_no_block_is_only_right_outside_a_module() {
    let cx = context();
    let text = "%0 = \"a.b\"() : () -> i1\n\"a.c\"() ({\n  \"a.d\"(%0) : (i1) -> ()\n}) : () -> ()";
    let mut body = read(&cx, text).unwrap();
    let block = body.entry(body.regions(body.root())[0]).unwrap();
    let [maker, user] = body.block_ops(block).collect::<Vec<_>>()[..] else { panic!("two") };
    body.detach(maker);
    let error = verify(&cx, body.op(body.root())).unwrap_err();
    assert_eq!(error.message, "operation's operand is unlinked");
    body.detach(user);
    assert!(verify(&cx, body.op(user)).is_ok(), "neither has a place yet");
}

#[test]
fn an_operation_written_alone_names_what_is_outside() {
    let cx = context();
    let text = "%0:2 = \"a.b\"() : () -> (i1, i1)\n%1 = \"a.b\"() : () -> i1\n\"a.c\"() ({\n  \
                %2 = \"a.d\"(%1, %0#1)[^bb2] : (i1, i1) -> i1\n^bb1:\n  \"a.d\"() : () -> ()\n\
                ^bb2:\n  \"a.d\"() : () -> ()\n}) : () -> ()";
    let body = read(&cx, text).unwrap();
    let last = body.last_op(body.entry(body.regions(body.root())[0]).unwrap()).unwrap();
    let inner = body.first_op(body.entry(body.regions(last)[0]).unwrap()).unwrap();
    let options = PrintOptions { generic: true, ..PrintOptions::default() };
    let shown = print_op(&cx, body.op(inner), &options);
    assert_eq!(shown, "%0 = \"a.d\"(%1, %2#1)[^bb2] : (i1, i1) -> i1\n");
}

#[test]
fn a_part_of_a_body_gets_its_names_from_outside() {
    let cx = context();
    let text = "%0:2 = \"a.b\"() : () -> (i1, i1)\n\"a.c\"(%0#1) ({\n^bb0(%x: i1):\n  \
                \"a.d\"(%0#1)[^bb1] : (i1) -> ()\n^bb1:\n  \"a.e\"() : () -> ()\n}) : (i1) -> ()";
    let body = read(&cx, text).unwrap();
    let module = body.entry(body.regions(body.root())[0]).unwrap();
    let mut asked = Vec::new();
    let mut give = |_: &Body, about: Named| {
        assert!(!asked.contains(&about), "each name is asked for once");
        asked.push(about);
        format!("n{}", asked.len())
    };
    let user = body.last_op(module).unwrap();
    let shown = print_part(&cx, &body, PrintOptions::default(), &mut give, |p| {
        p.region(body.regions(user)[0], true, true, true);
        p.text(" ");
        p.nested_op(body.first_op(module).unwrap());
        p.text(" ");
        p.nested_op(user);
    });
    let region = "{\n^n1(%n2: i1):\n  \"a.d\"(%n3)[^n4] : (i1) -> ()\n^n4:  // pred: ^n1\n  \
                  \"a.e\"() : () -> ()\n}";
    let maker = "%n5, %n3 = \"a.b\"() : () -> (i1, i1)";
    assert_eq!(shown, format!("{region} {maker} \"a.c\"(%n3) ({region}) : (i1) -> ()"));
}

#[test]
fn an_operation_alone_names_what_is_outside_first() {
    let cx = context();
    let text = "%0 = \"a.b\"() : () -> i1\n%1 = \"a.b\"() : () -> i1\n%2 = \"a.c\"(%1) ({\n  \
                %3 = \"a.d\"(%0) : (i1) -> i1\n  \"a.e\"(%3) : (i1) -> ()\n}) : (i1) -> i1";
    let body = read(&cx, text).unwrap();
    let module = body.entry(body.regions(body.root())[0]).unwrap();
    let alone = body.op(body.last_op(module).unwrap());
    let shown = "%0 = \"a.c\"(%1) ({\n  %3 = \"a.d\"(%2) : (i1) -> i1\n  \
                 \"a.e\"(%3) : (i1) -> ()\n}) : (i1) -> i1\n";
    assert_eq!(print_op(&cx, alone, &PrintOptions::default()), shown);
}

#[test]
fn an_operation_alone_uses_the_names_of_the_module() {
    let cx = context();
    let text = "%0:2 = \"a.b\"() : () -> (i1, i1)\n%1:2 = \"a.b\"() : () -> (i1, i1)\n\
                \"a.c\"(%0#1, %0#0) : (i1, i1) -> ()\n\"a.c\"(%0#1, %1#1) : (i1, i1) -> ()";
    let mut body = read(&cx, text).unwrap();
    let ops: Vec<_> = body.block_ops(body.entry(body.regions(body.root())[0]).unwrap()).collect();
    for (op, place, name) in [(ops[0], 0, "a"), (ops[0], 1, "b"), (ops[1], 0, "c")] {
        body.set_value_name(body.result(op, place), Some(cx.str(name)));
    }
    let alone = |op: OpId| print_op(&cx, body.op(op), &PrintOptions::default());
    assert_eq!(alone(ops[2]), "\"a.c\"(%b, %a) : (i1, i1) -> ()\n");
    assert_eq!(alone(ops[3]), "\"a.c\"(%b, %c#1) : (i1, i1) -> ()\n");
}

#[test]
fn a_map_can_be_about_values() {
    let cx = context();
    let read = |text: &str| {
        let source = cx.add_source("t", text);
        let mut reader = OpReader::new(&cx, source, 0..text.len());
        let (map, places) = reader.text.affine_map_of_values().map_err(|e| e.message.clone())?;
        Ok::<_, String>((map.to_string(), places))
    };
    let map = "()[s0, s1] -> (s0 + 1, s1, s0 - 4)".to_owned();
    assert_eq!(read("[%i + 1, %j, %i - 4]"), Ok((map, vec![1, 9])));
    assert_eq!(read("[]"), Ok(("() -> ()".to_owned(), vec![])));
    assert!(read("[%i +]").unwrap_err().contains("missing right operand"));
}

#[test]
fn errors_name_the_place() {
    let cases = [
        ("\"a.b\"(", "t:1:6: error: expected ')' to end operand list"),
        ("%a = \"a.b\"() : () -> ()", "t:1:1: error: cannot name an operation with no results"),
        ("\"a.b\"() : (i32) -> ()", "t:1:11: error: expected 0 operand types but had 1"),
        (
            "%a = \"a.b\"() : () -> i32\n%a = \"a.b\"() : () -> i32",
            "t:2:1: error: redefinition of SSA value '%a'",
        ),
        (
            "\"a.b\"() ({\n  \"a.c\"()[^bb1] : () -> ()\n}) : () -> ()",
            "t:2:11: error: reference to an undefined block",
        ),
        (
            "\"a.b\"() ({\n^a:\n  \"a.c\"()[^b] : () -> ()\n^b:\n  \"a.d\"(%x) : (i32) -> ()\n^c:\n  \
             %x = \"a.e\"() : () -> i32\n}) : () -> ()",
            "t:5:3: error: operand #0 does not dominate this use",
        ),
        (
            "\"builtin.module\"() : () -> ()",
            "t:1:1: error: 'builtin.module' op requires one region",
        ),
        (
            "\"builtin.module\"() ({}) : () -> ()",
            "t:1:1: error: 'builtin.module' op region #0 ('bodyRegion') failed to verify constraint: \
             region with 1 blocks",
        ),
        (r#""a.b"() {a = "\1z"}"#, "t:1:15: error: unknown escape in string literal"),
        (
            "\"a.b\"() : () -> i16777216",
            "t:1:17: error: integer bitwidth is limited to 16777215 bits",
        ),
        (
            "\"a.b\"() {a = dense<[true, 2]> : tensor<2xi8>} : () -> ()",
            "t:1:21: error: expected i1 type for 'true' or 'false' values",
        ),
        ("#a = #b", "t:1:7: error: undefined symbol alias id 'b'"),
        ("module { \"a.b\"() : () -> ()", "t:1:27: error: expected operation name in quotes"),
    ];
    for (text, error) in cases {
        let cx = context();
        assert_eq!(read(&cx, text).err().as_deref(), Some(error), "{text}");
    }
}

#[test]
fn brackets_and_strings_in_unknown_symbols_have_to_end() {
    let unbalanced = "error: unbalanced '(' character in pretty dialect name";
    let cases = [
        ("#x<(>", 16, unbalanced),
        // The place of the last string before the mistake.
        (r#"#x<"y" (>"#, 17, unbalanced),
        (r#"#x<"y\z" (>"#, 19, "error: unknown escape in string literal"),
    ];
    for (text, column, error) in cases {
        let found = read(&context(), &format!("\"a.b\"() {{a = {text}}} : () -> ()")).err();
        assert_eq!(found, Some(format!("t:1:{column}: {error}")), "{text}");
    }
}

/// What the real mlir-opt prints for these.
#[test]
fn values_at_the_edge() {
    let cases = [
        (r#"{a = "\\1z"}"#, None),
        (r#"{a = #x<"y"> : i32}"#, None),
        (
            r#"{a = #x<a<"b>" -> [d]>>, b = #x<a<b>c>, c = !x<c<"<">>}"#,
            Some(r#"{a = #x.a<"b>" -> [d]>, b = #x<a<b>c>, c = !x.c<"<">}"#),
        ),
        // The real one prints `#x.a<b>, c<d>`, and can't read that.
        ("{a = #x<a<b>, c<d>>}", None),
        ("{a = dense<[1, 0]> : tensor<2xi1>}", Some("{a = dense<[true, false]> : tensor<2xi1>}")),
        ("{a = 0x7F : f8E4M3FN, b = 0x7C01 : f16, c = 0x80 : f8E4M3FNUZ}", None),
        ("{a = 0x7E : f8E4M3FN}", Some("{a = 4.480000e+02 : f8E4M3FN}")),
        // What is out of reach of a format is infinite, zero or the nearest number there is.
        ("{a = 1.696767728166372E-313 : f64}", None),
        ("{a = 4.9E-324 : f64}", Some("{a = 4.940660e-324 : f64}")),
        ("{a = 1.0E-400 : f64}", Some("{a = 0.000000e+00 : f64}")),
        ("{a = 1.8E+308 : f64}", Some("{a = 0x7FF0000000000000 : f64}")),
        ("{a = -1.0E+400 : f32}", Some("{a = 0xFF800000 : f32}")),
        ("{a = dense<1.0E-313> : tensor<f64>}", Some("{a = dense<1.000000e-313> : tensor<f64>}")),
        ("{a = i16777215}", None),
        (
            "{a = affine_map<(d0, d1) -> (d0 - d0 floordiv 4 * 4, (d0 * 4 + d1) floordiv 4)>}",
            Some("{a = affine_map<(d0, d1) -> (d0 mod 4, d0 + d1 floordiv 4)>}"),
        ),
        (
            "{a = affine_map<(d0, d1) -> (d1 - d0 floordiv 4 * 4)>}",
            Some("{a = affine_map<(d0, d1) -> (d1 - (d0 floordiv 4) * 4)>}"),
        ),
    ];
    for (text, printed) in cases {
        let cx = context();
        let body = read(&cx, &format!("\"a.b\"() {text} : () -> ()")).expect("a right module");
        let printed = format!("  \"a.b\"() {} : () -> ()\n", printed.unwrap_or(text));
        let options = PrintOptions { local_scope: true, ..PrintOptions::default() };
        let all = print_op(&cx, body.op(body.root()), &options);
        assert!(all.contains(&printed), "{all}");
    }
}

#[test]
fn users_and_long_values() {
    let text = "%0 = \"a.b\"() : () -> i32\n%1:2 = \"a.c\"(%0, %0) : (i32, i32) -> (i32, i32)\n\
                \"a.d\"(%0, %1#1) {a = dense<[1, 2, 3]> : tensor<3xi8>, \
                b = dense<[1, 2, 3, 4]> : tensor<4xi8>} : (i32, i32) -> ()\n";
    let expected = "module {
  %0 = \"a.b\"() : () -> i32 // users: %2, %1#0, %1#1
  %1:2 = \"a.c\"(%0, %0) : (i32, i32) -> (i32, i32) // users: (unused), (%2)
  \"a.d\"(%0, %1#1) {a = dense<[1, 2, 3]> : tensor<3xi8>, \
b = dense_resource<__elided__> : tensor<4xi8>} : (i32, i32) -> () // id: %2
}
";
    let cx = context();
    let body = read(&cx, text).expect("a right module");
    let options =
        PrintOptions { value_users: true, elide_elements_over: Some(3), ..PrintOptions::default() };
    assert_eq!(print_op(&cx, body.op(body.root()), &options), expected);
}

/// The order of operations is known at once in a block that was numbered, and must stay right when
/// more are put into it.
#[test]
fn order_in_a_block() {
    let cx = context();
    let mut body = read(&cx, "\"a.b\"() : () -> ()\n\"a.c\"() : () -> ()").expect("a right module");
    let block = body.entry(body.regions(body.root())[0]).expect("a block");
    let mut order: Vec<_> = body.block_ops(block).collect();
    body.number_block(block);
    let state = || OpState::new(cx.name("a.d"), Loc::UNKNOWN);
    order.push(body.insert(state(), Place::End(block)));
    order.insert(1, body.insert(state(), Place::Before(order[1])));
    order.push(body.insert(state(), Place::End(block)));
    for (at, one) in order.iter().enumerate() {
        let later = order.iter().map(|other| body.is_before(*one, *other));
        assert_eq!(later.collect::<Vec<_>>(), [0, 1, 2, 3, 4].map(|other| at < other));
    }
}

#[test]
fn unknown_dialects_have_to_be_allowed() {
    let text = "\"a.b\"() : () -> ()";
    for allowed in [false, true] {
        let cx = Context::new(vec![]);
        let cx = if allowed { cx.with_unregistered(true) } else { cx };
        let source = cx.add_source("t", text);
        assert_eq!(parse(&cx, source, 0..text.len()).is_ok(), allowed);
    }
}

/// Whatever is in a block that nothing leads to never runs, so all other blocks are on each way to it.
#[test]
fn everything_dominates_what_is_never_reached() {
    let cx = context();
    let text = "\"a.b\"() ({\n  \"a.c\"() : () -> ()\n^bb1:\n  \"a.d\"() : () -> ()\n}) : () -> ()";
    let body = read(&cx, text).expect("a right module");
    let block = body.entry(body.regions(body.root())[0]).expect("a module's block");
    let op = body.first_op(block).expect("an operation");
    let blocks: Vec<_> = body.region_blocks(body.regions(op)[0]).collect();
    let dominance = Dominance::new(&body, body.root());
    assert!(dominance.block_dominates(&body, blocks[0], blocks[1]));
    assert!(!dominance.block_dominates(&body, blocks[1], blocks[0]));
}

/// An operation with a region of two blocks, and one without after it.
fn two_operations(cx: &Context) -> (Body, [OpId; 2], RegionId) {
    let text = "\"a.b\"() ({\n  \"a.c\"()[^bb1, ^bb1] : () -> ()\n^bb1:\n  \"a.d\"() : () -> ()\n}) : \
                () -> ()\n\"a.e\"() : () -> ()";
    let body = read(cx, text).expect("a right module");
    let block = body.entry(body.regions(body.root())[0]).expect("a module's block");
    let ops: Vec<OpId> = body.block_ops(block).collect();
    let region = body.regions(ops[0])[0];
    (body, [ops[0], ops[1]], region)
}

#[test]
fn successors_can_change() {
    let (mut body, [_, other], region) = two_operations(&context());
    let blocks: Vec<_> = body.region_blocks(region).collect();
    let jump = body.first_op(blocks[0]).expect("a.c");
    let uses = |body: &Body| body.block_uses(blocks[1]).collect::<Vec<_>>();
    assert_eq!(uses(&body), [(jump, 0), (jump, 1)]);

    body.set_successors(jump, &blocks[1..]);
    assert_eq!(uses(&body), [(jump, 0)]);
    body.set_successors(other, &blocks[1..]);
    assert_eq!(uses(&body), [(other, 0), (jump, 0)], "the newest comes first");
    body.set_successors(other, &[]);
    assert_eq!(uses(&body), [(jump, 0)]);
}

#[test]
fn a_region_can_go_to_another_operation() {
    let cx = context();
    let (mut body, [first, second], region) = two_operations(&cx);
    body.detach_region(region);
    assert_eq!((body.regions(first).len(), body.owner(region)), (0, None));
    body.add_region(second, region);
    assert_eq!((body.regions(second), body.owner(region)), (&[region][..], Some(second)));
    let expected = "module {\n  \"a.b\"() : () -> ()\n  \"a.e\"() ({\n    \"a.c\"()[^bb1, ^bb1] : () -> \
                    ()\n  ^bb1:  // 2 preds: ^bb0, ^bb0\n    \"a.d\"() : () -> ()\n  }) : () -> ()\n}\n";
    let printed = print_op(&cx, body.op(body.root()), &PrintOptions::default());
    assert_eq!(printed, expected);
}

#[test]
fn deep_nesting_is_an_error() {
    for (open, times) in [("\"a.b\"() ({", 100_000), ("\"a.b\"() {a = ", 1), ("#a = [", 1)] {
        let nested = if times == 1 { "[".repeat(100_000) } else { String::new() };
        let text = open.repeat(times) + &nested;
        assert!(read(&context(), &text).is_err());
    }
    let types = format!("\"a.b\"() : () -> {}", "tuple<".repeat(100_000));
    assert!(read(&context(), &types).is_err());
}

/// What to put next into a random module.
#[derive(Clone, Debug)]
struct Step {
    operands: Vec<prop::sample::Index>,
    results: Vec<usize>,
    attr: Option<i64>,
    inside: Vec<Step>,
    named_place: bool,
}

fn steps() -> impl Strategy<Value = Vec<Step>> {
    let step = |inside: BoxedStrategy<Vec<Step>>| {
        let operands = prop::collection::vec(any::<prop::sample::Index>(), 0..3);
        let results = prop::collection::vec(0..5usize, 0..4);
        let all = (operands, results, any::<Option<i64>>(), inside, any::<bool>());
        prop::collection::vec(
            all.prop_map(|(operands, results, attr, inside, named_place)| Step {
                operands,
                results,
                attr,
                inside,
                named_place,
            }),
            0..6,
        )
    };
    step(Just(Vec::new()).boxed()).prop_recursive(4, 60, 6, step)
}

fn build(cx: &Context, body: &mut Body, at: OpId, steps: &[Step], seen: &mut Vec<ValueId>) {
    let types = [
        Type::I32,
        cx.int_type(7),
        cx.float_type(FloatKind::F32),
        cx.function_type(&[Type::I32], &[]),
        cx.function_type(&[], &[Type::INDEX, Type::F64]),
    ];
    let before = seen.len();
    for step in steps {
        let operands: Vec<_> = if seen.is_empty() {
            Vec::new()
        } else {
            step.operands.iter().map(|i| *i.get(seen)).collect()
        };
        let results: Vec<_> = step.results.iter().map(|&at| types[at]).collect();
        let loc = if step.named_place { Loc::attribute(attrs_loc(cx)) } else { Loc::UNKNOWN };
        let mut state = OpState::new(cx.name("some.op"), loc).operands(&operands).results(&results);
        state.attrs =
            step.attr.map(|value| cx.dict(vec![(cx.str("a b"), cx.int(Type::I64, value))]));
        if !step.inside.is_empty() {
            let region = body.new_region();
            body.append_block(region);
            state = state.region(region);
        }
        let op = body.insert(state, Place::Before(at));
        put_inside(cx, body, op, &step.inside, seen);
        seen.extend(body.results(op));
    }
    seen.truncate(before);
}

fn put_inside(cx: &Context, body: &mut Body, op: OpId, steps: &[Step], seen: &mut Vec<ValueId>) {
    let Some(&region) = body.regions(op).first() else { return };
    let block = body.entry(region).expect("the block made with the operation");
    let end = body.insert(OpState::new(cx.name("some.end"), Loc::UNKNOWN), Place::End(block));
    build(cx, body, end, steps, seen);
}

fn attrs_loc(cx: &Context) -> Attr {
    use forklift_ir::data::{AttrData, Location};
    cx.attr(AttrData::Location(Location::File { name: cx.str("f"), start: (3, 4), end: (3, 4) }))
}

proptest! {
    #[test]
    fn what_is_printed_can_be_read(steps in steps()) {
        let cx = context();
        let mut body = read(&cx, "\"some.end\"() : () -> ()").expect("one operation");
        let block = body.entry(body.regions(body.root())[0]).expect("a module's block");
        let end = body.first_op(block).expect("the operation above");
        build(&cx, &mut body, end, &steps, &mut Vec::new());
        prop_assert!(verify(&cx, body.op(body.root())).is_ok());
        let text = generic(&cx, &body);
        let again = read(&cx, &text).expect("text that was printed");
        prop_assert_eq!(generic(&cx, &again), text);
    }

    #[test]
    fn no_text_makes_the_reader_panic(text in "([%^#!]?[ab]|\"a.b\"|[(){}<>=:,\\[\\]]|->|i32|loc|dense|module| |1|x)*") {
        let _ = read(&context(), &text);
    }
}
