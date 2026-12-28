//! Checks that none of MLIR's test files that pass so far reaches. The messages are from
//! `mlir/test/lib/Dialect/Test/TestOpDefs.cpp`.

use forklift_ir::Context;
use forklift_ir::text::parse;
use forklift_ir::verify::verify;

/// What is said about an operation that can use `%i` (`index`), `%n` (`i32`), `%f` (`f32`) and `%t`
/// (`tensor<?xf32>`).
fn said(op: &str) -> String {
    let cx = Context::new(vec![forklift_test::dialect()]).with_unregistered(true);
    let text =
        format!("%i, %n, %f, %t = \"x.make\"() : () -> (index, i32, f32, tensor<?xf32>)\n{op}\n");
    let source = cx.add_source("t", &text);
    let module = parse(&cx, source, 0..text.len()).unwrap_or_else(|e| panic!("{}", e[0].message));
    verify(&cx, module.op(module.root())).err().map_or(String::new(), |error| error.message)
}

#[test]
fn bounds_are_checked() {
    let reify = |operand: &str, attrs: &str| {
        said(&format!("\"test.reify_bound\"({operand}) {{{attrs}}} : ({}) -> index", {
            match operand {
                "%i" => "index",
                "%n" => "i32",
                "%f" => "f32",
                _ => "tensor<?xf32>",
            }
        }))
    };
    let vscale = "expected 'vscale_min' if and only if 'scalable'";
    for (operand, attrs, message) in [
        ("%i", "", ""),
        ("%t", "dim = 0 : i64, type = \"LB\"", ""),
        ("%n", "allow_integer_type, type = \"UB\"", ""),
        ("%i", "scalable, vscale_min = 1 : i64, vscale_max = 2 : i64", ""),
        ("%i", "type = \"XY\"", "invalid bound type 'XY', expected 'EQ', 'LB', or 'UB'"),
        ("%t", "", "expected 'dim' attribute for shaped type variable"),
        ("%n", "", "integer variable requires 'allow_integer_type'"),
        ("%i", "dim = 0 : i64", "unexpected 'dim' attribute for index/integer variable"),
        ("%f", "", "expected index-typed/integer-typed variable or shape type variable"),
        ("%i", "constant, scalable", "'scalable' and 'constant' are mutually exlusive"),
        ("%i", "scalable, vscale_max = 2 : i64", vscale),
        ("%i", "scalable, vscale_min = 2 : i64", vscale),
        ("%i", "vscale_min = 2 : i64", vscale),
    ] {
        let wanted = if message.is_empty() { "" } else { "'test.reify_bound' op " };
        assert_eq!(reify(operand, attrs), format!("{wanted}{message}"), "{operand} {attrs}");
    }
}

#[test]
fn comparisons_are_checked() {
    let compare = |count: usize, attrs: &str| {
        let (values, types) = (vec!["%i"; count].join(", "), vec!["index"; count].join(", "));
        said(&format!("\"test.compare\"({values}) {{{attrs}}} : ({types}) -> ()"))
    };
    let map = "lhs_map = affine_map<(d0, d1)[s0] -> (d0 + d1 + s0)>";
    let twice = "'compose' not supported when 'lhs_map' or 'rhs_map' is present";
    for (count, attrs, message) in [
        (2, "compose", ""),
        (4, map, ""),
        (3, "rhs_map = affine_map<(d0, d1) -> (d0 + d1)>", ""),
        (3, "", "expected 2 operands, but got 3"),
        (2, map, "expected 4 operands, but got 2"),
        (4, &format!("{map}, compose"), twice),
        (2, "rhs_map = affine_map<(d0) -> (d0)>, compose", twice),
    ] {
        let wanted = if message.is_empty() { "" } else { "'test.compare' op " };
        assert_eq!(compare(count, attrs), format!("{wanted}{message}"), "{count} {attrs}");
    }
}

#[test]
fn calls_are_checked() {
    assert_eq!(
        said("test.call @nobody() : () -> ()"),
        "'test.call' op 'nobody' does not reference a valid function"
    );
    // Something else can have the name.
    let named = "\"test.symbol\"() {sym_name = \"it\"} : () -> ()\ntest.call @it() : () -> ()";
    assert_eq!(said(named), "'test.call' op 'it' does not reference a valid function");
}
