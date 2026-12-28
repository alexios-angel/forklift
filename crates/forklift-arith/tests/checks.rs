//! Checks that MLIR's own test files leave out.

use forklift_ir::Context;
use forklift_ir::text::parse;
use forklift_ir::verify::verify;

/// What is wrong with a module, if anything is.
fn mistake(text: &str) -> Option<String> {
    let cx = Context::new(vec![forklift_arith::dialect()]);
    let source = cx.add_source("t", text);
    let module =
        parse(&cx, source, 0..text.len()).unwrap_or_else(|e| panic!("{}", e[0].render(&cx)));
    verify(&cx, module.op(module.root())).err().map(|error| error.message)
}

/// Nobody can see whether all elements of a resource are equal.
#[test]
fn a_resource_cannot_fill_a_scalable_vector() {
    let constant = |ty| mistake(&format!("%0 = arith.constant dense_resource<x> : {ty}"));
    assert_eq!(constant("vector<4xi32>"), None);
    let message = constant("vector<[4]xi32>").expect("a mistake");
    assert!(message.contains("scalable vectors with elements attribute"), "{message}");
}
