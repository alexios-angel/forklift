//! What the dialects declare has code where it needs it.

/// In MLIR the casts have a second check, of the widths. Here the rule that says which casts are
/// possible has it already, so that check would never find anything.
const KNOWN: [&str; 9] = [
    "arith.convertf: verify",
    "arith.extf: verify",
    "arith.extsi: verify",
    "arith.extui: verify",
    // It names only products with `vector.vscale`, a dialect that isn't here.
    "arith.muli: OpAsmOpInterface",
    "arith.scaling_extf: verify",
    "arith.scaling_truncf: verify",
    "arith.truncf: verify",
    "arith.trunci: verify",
];

#[test]
fn only_what_is_known_is_left_out() {
    let dialects = forklift_all::dialects();
    let missing: Vec<_> = dialects.iter().flat_map(|dialect| dialect.missing()).collect();
    assert_eq!(missing, KNOWN);
}
