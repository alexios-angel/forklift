//! What the dialect declares and has no code for is known.

/// Of the files of MLIR that count, only `IR/recursive-type.mlir` needs one of these, `test_rec_alias`.
/// The two operations named `..._from_type_interface` leave the names to their types.
const KNOWN: &[&str] = &[
    "test.affine_scope: syntax",
    "test.attr_with_loc: OptionalLoc",
    "test.block_argument_name_from_type_interface: OpAsmOpInterface",
    "test.conversion_func_op: syntax",
    "test.conversion_func_op: FunctionOpInterface",
    "test.crashing_return: verify",
    "test.crashing_return: RegionBranchTerminatorOpInterface",
    "test.dummy_op_with_successor_ref: DummySuccessorRef",
    "test.format_custom_directive_attrdict: CustomDirectiveAttrDict",
    "test.format_custom_directive_attributes: CustomDirectiveAttributes",
    "test.format_custom_directive_operands: CustomDirectiveOperands",
    "test.format_custom_directive_operands_and_types: CustomDirectiveOperandsAndTypes",
    "test.format_custom_directive_regions: CustomDirectiveRegions",
    "test.format_custom_directive_results: CustomDirectiveResults",
    "test.format_custom_directive_results_with_type_refs: CustomDirectiveResults",
    "test.format_custom_directive_results_with_type_refs: CustomDirectiveWithTypeRefs",
    "test.format_custom_directive_spacing: CustomDirectiveSpacing",
    "test.format_custom_directive_spacing: CustomDirectiveSpacing",
    "test.format_custom_directive_successors: CustomDirectiveSuccessors",
    "test.format_custom_directive_with_optional_operand_ref: CustomDirectiveOptionalOperandRef",
    "test.graph_loop: LoopLikeOpInterface",
    "test.linalg_conv_op: DestinationStyleOpInterface",
    "test.linalg_fill_op: DestinationStyleOpInterface",
    "test.parse_b64: syntax",
    "test.parse_custom_operation_name_api: CustomOperationNameEntry",
    "test.parse_integer_literal: syntax",
    "test.parse_wrapped_keyword: syntax",
    "test.result_name_from_type_interface: OpAsmOpInterface",
    "test.typed_attr: AttrElideType",
    "test.cmpnd_a: syntax",
    "test.custom_type: CustomTypeA",
    "test.custom_type: CustomTypeB",
    "test.custom_type_spacing: CustomTypeA",
    "test.custom_type_spacing: CustomTypeA",
    "test.custom_type_string: FooString",
    "test.custom_type_string: BarString",
    "test.newline_and_indent: syntax",
    "test.test_rec_alias: syntax",
    "test.test_type_with_layout: syntax",
    "test.cmpnd_a: syntax",
    "test.custom_anchor: TrueFalse",
    "test.decimal_shape: syntax",
    "test.newline_and_indent: syntax",
    "test.slash_attr: syntax",
];

#[test]
fn only_what_is_known_is_left_out() {
    assert_eq!(forklift_test::dialect().missing(), KNOWN);
}
