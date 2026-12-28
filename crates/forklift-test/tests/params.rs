//! Types and attributes with a syntax of their own. The words are from
//! `mlir/test/lib/Dialect/Test/{TestAttributes,TestTypes}.cpp`, except where C++ stops or says
//! nothing.

use forklift_ir::Context;
use forklift_ir::text::{PrintOptions, parse, print_op};
use forklift_ir::verify::verify;

/// How an attribute is printed, or what is wrong with it.
fn read(attr: &str) -> Result<String, String> {
    let cx = Context::new(vec![forklift_test::dialect()]).with_unregistered(true);
    let text = format!("\"x.op\"() {{a = {attr}}} : () -> ()\n");
    let source = cx.add_source("t", &text);
    let module = parse(&cx, source, 0..text.len()).map_err(|errors| errors[0].message.clone())?;
    verify(&cx, module.op(module.root())).map_err(|error| error.message)?;
    let printed = print_op(&cx, module.op(module.root()), &PrintOptions::default());
    let line = printed.lines().nth(1).unwrap_or_default().trim();
    Ok(line.trim_start_matches("\"x.op\"() {a = ").trim_end_matches("} : () -> ()").to_owned())
}

#[test]
fn own_syntax_comes_back() {
    for (attr, printed) in [
        ("!test.int<S, 4>", "!test.int<signed, 4>"),
        ("!test.int<none, 8>", "!test.int<none, 8>"),
        ("#test.i64_elements<[1, 2]> : vector<2xi64>", ""),
        ("#test.i64_elements<[18446744073709551615]> : tensor<1xi64>", ""),
        ("#test.i64_elements<[]> : tensor<0xi64>", ""),
        ("#test.sub_elements_access<1 : i32, \"a\", [@b]>", ""),
        ("!test.dynamic_singleton", ""),
        ("#test.dynamic_pair<i32, \"a\">", ""),
        ("#test.dynamic_custom_assembly_format<i32:f64>", ""),
    ] {
        let wanted = if printed.is_empty() { attr } else { printed };
        assert_eq!(read(attr).as_deref(), Ok(wanted));
    }
}

#[test]
fn wrong_syntax_is_refused() {
    let few = "number of elements does not match the provided shape type, got: 1, but expected: 2";
    let square = "expected single rank 64-bit shape type, but got: vector<1x1xi64>";
    let missing =
        "'x.op' op TestSymbolRefAttr::verifySymbolUses: '@b' does not reference a valid symbol";
    for (attr, message) in [
        ("!test.int<4>", "expected valid keyword"),
        ("!test.int<big, 4>", "expected signed, unsigned, or none"),
        ("!test.int<signed, 9>", "expected at most 8 bits"),
        ("#test.i64_elements<[1]> : vector<2xi64>", few),
        ("#test.i64_elements<[1]> : vector<1x1xi64>", square),
        ("#test.i64_elements<[1]>", "expected a trailing type"),
        ("#test.i64_elements<[1]> : tensor<?xi64>", "expected a type with a static shape"),
        ("#test.sub_elements_access<1, 2>", "expected ','"),
        ("#test.symbol_ref_attr<@b>", missing),
        ("!test.dynamic_pair<i32>", "expected 2 type arguments, but had 1"),
    ] {
        assert_eq!(read(attr), Err(message.to_owned()), "{attr}");
    }
}
