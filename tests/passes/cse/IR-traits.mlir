module {
  func.func @succeededSameOperandsElementType(%arg0: tensor<10x10xf32>, %arg1: tensor<1xf32>, %arg2: vector<1xf32>, %arg3: tensor<1xi32>, %arg4: f32) {
    %0 = "test.same_operand_element_type"(%arg1, %arg1) : (tensor<1xf32>, tensor<1xf32>) -> tensor<1xi32>
    %1 = "test.same_operand_element_type"(%arg1, %arg0) : (tensor<1xf32>, tensor<10x10xf32>) -> tensor<1xi32>
    %2 = "test.same_operand_element_type"(%arg0, %arg2) : (tensor<10x10xf32>, vector<1xf32>) -> tensor<1xi32>
    %3 = "test.same_operand_element_type"(%arg2, %arg1) : (vector<1xf32>, tensor<1xf32>) -> tensor<1xi32>
    %4 = "test.same_operand_element_type"(%arg2, %arg1) : (vector<1xf32>, tensor<1xf32>) -> tensor<121xi32>
    %5 = "test.same_operand_element_type"(%arg4, %arg4) : (f32, f32) -> i32
    %6 = "test.same_operand_element_type"(%arg4, %arg1) : (f32, tensor<1xf32>) -> tensor<121xi32>
    %7 = "test.same_operand_element_type"(%arg4, %arg2) : (f32, vector<1xf32>) -> tensor<121xi32>
    %8 = "test.same_operand_element_type"(%arg4, %arg0) : (f32, tensor<10x10xf32>) -> tensor<121xi32>
    return
  }
}

// -----
module {
  func.func @failedSameOperandElementType(%arg0: tensor<1xf32>, %arg1: tensor<1xi32>) {
    %0 = "test.same_operand_element_type"(%arg0, %arg1) : (tensor<1xf32>, tensor<1xi32>) -> tensor<1xf32>
  }
}

// -----
module {
  func.func @failedSameOperandAndResultElementType_no_operands() {
    %0 = "test.same_operand_element_type"() : () -> tensor<1xf32>
  }
}

// -----
module {
  func.func @failedSameOperandElementType_scalar_type_mismatch(%arg0: i32, %arg1: f32) {
    %0 = "test.same_operand_element_type"(%arg1, %arg0) : (f32, i32) -> tensor<1xf32>
  }
}

// -----
module {
  func.func @succeededSameOperandAndResultElementType(%arg0: tensor<10x10xf32>, %arg1: tensor<1xf32>, %arg2: vector<1xf32>, %arg3: tensor<1xi32>, %arg4: f32) {
    %0 = "test.same_operand_and_result_element_type"(%arg1, %arg1) : (tensor<1xf32>, tensor<1xf32>) -> tensor<1xf32>
    %1 = "test.same_operand_and_result_element_type"(%arg1, %arg0) : (tensor<1xf32>, tensor<10x10xf32>) -> tensor<1xf32>
    %2 = "test.same_operand_and_result_element_type"(%arg0, %arg2) : (tensor<10x10xf32>, vector<1xf32>) -> tensor<1xf32>
    %3 = "test.same_operand_and_result_element_type"(%arg2, %arg1) : (vector<1xf32>, tensor<1xf32>) -> tensor<1xf32>
    %4 = "test.same_operand_and_result_element_type"(%arg2, %arg1) : (vector<1xf32>, tensor<1xf32>) -> tensor<121xf32>
    %5 = "test.same_operand_and_result_element_type"(%arg4, %arg4) : (f32, f32) -> f32
    %6 = "test.same_operand_and_result_element_type"(%arg4, %arg1) : (f32, tensor<1xf32>) -> tensor<121xf32>
    %7 = "test.same_operand_and_result_element_type"(%arg4, %arg2) : (f32, vector<1xf32>) -> tensor<121xf32>
    %8 = "test.same_operand_and_result_element_type"(%arg4, %arg0) : (f32, tensor<10x10xf32>) -> tensor<121xf32>
    return
  }
}

// -----
module {
  func.func @failedSameOperandAndResultElementType_operand_result_mismatch(%arg0: tensor<1xf32>) {
    %0 = "test.same_operand_and_result_element_type"(%arg0, %arg0) : (tensor<1xf32>, tensor<1xf32>) -> tensor<1xi32>
  }
}

// -----
module {
  func.func @failedSameOperandAndResultElementType_operand_mismatch(%arg0: tensor<1xf32>, %arg1: tensor<1xi32>) {
    %0 = "test.same_operand_and_result_element_type"(%arg0, %arg1) : (tensor<1xf32>, tensor<1xi32>) -> tensor<1xf32>
  }
}

// -----
module {
  func.func @failedSameOperandAndResultElementType_result_mismatch(%arg0: tensor<1xf32>) {
    %0:2 = "test.same_operand_and_result_element_type"(%arg0) : (tensor<1xf32>) -> (tensor<1xf32>, tensor<1xi32>)
  }
}

// -----
module {
  func.func @failedSameOperandAndResultElementType_no_operands() {
    %0 = "test.same_operand_and_result_element_type"() : () -> tensor<1xf32>
  }
}

// -----
module {
  func.func @failedSameOperandAndResultElementType_no_results(%arg0: tensor<1xf32>) {
    "test.same_operand_and_result_element_type"(%arg0) : (tensor<1xf32>) -> ()
  }
}

// -----
module {
  func.func @succeededSameOperandShape(%arg0: tensor<10x10xf32>, %arg1: tensor<1xf32>, %arg2: memref<10x10xi32>, %arg3: tensor<*xf32>) {
    "test.same_operand_shape"(%arg1, %arg1) : (tensor<1xf32>, tensor<1xf32>) -> ()
    "test.same_operand_shape"(%arg0, %arg0) : (tensor<10x10xf32>, tensor<10x10xf32>) -> ()
    "test.same_operand_shape"(%arg1, %arg3) : (tensor<1xf32>, tensor<*xf32>) -> ()
    "test.same_operand_shape"(%arg0, %arg2) : (tensor<10x10xf32>, memref<10x10xi32>) -> ()
    return
  }
}

// -----
module {
  func.func @failedSameOperandShape_operand_mismatch(%arg0: tensor<10x10xf32>, %arg1: tensor<1xf32>) {
    "test.same_operand_shape"(%arg1, %arg0) : (tensor<1xf32>, tensor<10x10xf32>) -> ()
  }
}

// -----
module {
  func.func @failedSameOperandShape_no_operands() {
    "test.same_operand_shape"() : () -> ()
  }
}

// -----
module {
  func.func @succeededSameOperandAndResultShape(%arg0: tensor<10x10xf32>, %arg1: tensor<1xf32>, %arg2: tensor<*xf32>, %arg3: tensor<?xf32>) {
    %0 = "test.same_operand_and_result_shape"(%arg1, %arg1) : (tensor<1xf32>, tensor<1xf32>) -> tensor<1xf32>
    %1 = "test.same_operand_and_result_shape"(%arg0, %arg0) : (tensor<10x10xf32>, tensor<10x10xf32>) -> tensor<10x10xf32>
    %2 = "test.same_operand_and_result_shape"(%arg1, %arg2) : (tensor<1xf32>, tensor<*xf32>) -> tensor<1xf32>
    %3 = "test.same_operand_and_result_shape"(%arg1, %arg3) : (tensor<1xf32>, tensor<?xf32>) -> tensor<1xf32>
    %4 = "test.same_operand_and_result_shape"(%arg1, %arg3) : (tensor<1xf32>, tensor<?xf32>) -> memref<1xf32>
    return
  }
}

// -----
module {
  func.func @failedSameOperandAndResultShape_operand_result_mismatch(%arg0: tensor<10x10xf32>, %arg1: tensor<1xf32>) {
    %0 = "test.same_operand_and_result_shape"(%arg1, %arg0) : (tensor<1xf32>, tensor<10x10xf32>) -> tensor<10x10xf32>
  }
}

// -----
module {
  func.func @failedSameOperandAndResultShape_operand_result_mismatch(%arg0: tensor<10xf32>, %arg1: tensor<?xf32>) {
    %0 = "test.same_operand_and_result_shape"(%arg1, %arg0) : (tensor<?xf32>, tensor<10xf32>) -> tensor<3xf32>
  }
}

// -----
module {
  func.func @failedSameOperandAndResultShape_no_operands() {
    %0 = "test.same_operand_and_result_shape"() : () -> tensor<1xf32>
  }
}

// -----
module {
  func.func @failedSameOperandAndResultShape_no_operands(%arg0: tensor<1xf32>) {
    "test.same_operand_and_result_shape"(%arg0) : (tensor<1xf32>) -> ()
  }
}

// -----
module {
  func.func @succeededSameOperandAndResultType(%arg0: tensor<10x10xf32>, %arg1: tensor<1xf32>, %arg2: tensor<*xf32>, %arg3: tensor<?xf32>, %arg4: i32) {
    %0 = "test.same_operand_and_result_type"(%arg1, %arg1) : (tensor<1xf32>, tensor<1xf32>) -> tensor<1xf32>
    %1 = "test.same_operand_and_result_type"(%arg0, %arg0) : (tensor<10x10xf32>, tensor<10x10xf32>) -> tensor<10x10xf32>
    %2 = "test.same_operand_and_result_type"(%arg1, %arg2) : (tensor<1xf32>, tensor<*xf32>) -> tensor<1xf32>
    %3 = "test.same_operand_and_result_type"(%arg1, %arg3) : (tensor<1xf32>, tensor<?xf32>) -> tensor<1xf32>
    %4 = "test.same_operand_and_result_type"(%arg4, %arg4) : (i32, i32) -> i32
    return
  }
}

// -----
module {
  func.func @failedSameOperandAndResultType_operand_result_mismatch(%arg0: tensor<10xf32>, %arg1: tensor<20xf32>) {
    %0 = "test.same_operand_and_result_type"(%arg0, %arg1) : (tensor<10xf32>, tensor<20xf32>) -> tensor<10xf32>
    return
  }
}

// -----
module {
  func.func @failedSameOperandAndResultType_encoding_mismatch(%arg0: tensor<10xf32>, %arg1: tensor<10xf32>) {
    %0 = "test.same_operand_and_result_type"(%arg0, %arg1) : (tensor<10xf32>, tensor<10xf32>) -> tensor<10xf32, "enc">
    return
  }
}

// -----
module {
  func.func @failedElementwiseMappable_different_rankedness(%arg0: tensor<?xf32>, %arg1: tensor<*xf32>) {
    %0 = "test.elementwise_mappable"(%arg0, %arg1) : (tensor<?xf32>, tensor<*xf32>) -> tensor<*xf32>
    return
  }
}

// -----
module {
  func.func @failedElementwiseMappable_different_rank(%arg0: tensor<?xf32>, %arg1: tensor<?x?xf32>) {
    %0 = "test.elementwise_mappable"(%arg0, %arg1) : (tensor<?xf32>, tensor<?x?xf32>) -> tensor<?x?xf32>
    return
  }
}

// -----
module {
  func.func @elementwiseMappable_dynamic_shapes(%arg0: tensor<?xf32>, %arg1: tensor<5xf32>) {
    %0 = "test.elementwise_mappable"(%arg0, %arg1) : (tensor<?xf32>, tensor<5xf32>) -> tensor<?xf32>
    return
  }
}

// -----
module {
  func.func @failedElementwiseMappable_different_base_type(%arg0: vector<2xf32>, %arg1: tensor<2xf32>) {
    %0 = "test.elementwise_mappable"(%arg0, %arg1) : (vector<2xf32>, tensor<2xf32>) -> tensor<2xf32>
    return
  }
}

// -----
module {
  func.func @failedElementwiseMappable_non_scalar_output(%arg0: vector<2xf32>) {
    %0 = "test.elementwise_mappable"(%arg0) : (vector<2xf32>) -> f32
    return
  }
}

// -----
module {
  func.func @failedElementwiseMappable_non_scalar_result_all_scalar_input(%arg0: f32) {
    %0 = "test.elementwise_mappable"(%arg0) : (f32) -> tensor<f32>
    return
  }
}

// -----
module {
  func.func @failedElementwiseMappable_mixed_scalar_non_scalar_results(%arg0: tensor<10xf32>) {
    %0:2 = "test.elementwise_mappable"(%arg0) : (tensor<10xf32>) -> (f32, tensor<10xf32>)
    return
  }
}

// -----
module {
  func.func @failedElementwiseMappable_zero_results(%arg0: tensor<10xf32>) {
    "test.elementwise_mappable"(%arg0) : (tensor<10xf32>) -> ()
    return
  }
}

// -----
module {
  func.func @failedElementwiseMappable_zero_operands() {
    %0 = "test.elementwise_mappable"() : () -> tensor<6xf32>
    return
  }
}

// -----
module {
  func.func @succeededElementwiseMappable(%arg0: vector<2xf32>) {
    %0 = "test.elementwise_mappable"(%arg0) : (vector<2xf32>) -> vector<2xf16>
    return
  }
}

// -----
module {
  func.func @failedHasParent_wrong_parent() {
    "some.op"() ({
      "test.child"() : () -> ()
    }) : () -> ()
  }
}

// -----
module {
  func.func @succeededParentOneOf() {
    "test.parent"() ({
      "test.child_with_parent_one_of"() : () -> ()
      "test.finish"() : () -> ()
    }) : () -> ()
    return
  }
}

// -----
module {
  func.func @succeededParent1OneOf() {
    "test.parent1"() ({
      "test.child_with_parent_one_of"() : () -> ()
      "test.finish"() : () -> ()
    }) : () -> ()
    return
  }
}

// -----
module {
  func.func @failedParentOneOf_wrong_parent1() {
    "some.otherop"() ({
      "test.child_with_parent_one_of"() : () -> ()
      "test.finish"() : () -> ()
    }) : () -> ()
  }
}

// -----
module {
  func.func @succeededHasAncestor_direct_parent() {
    "test.parent"() ({
      "test.child_with_ancestor"() : () -> ()
      "test.finish"() : () -> ()
    }) : () -> ()
    return
  }
}

// -----
module {
  func.func @succeededHasAncestor_indirect() {
    "test.parent"() ({
      "some.intermediate_op"() ({
        "test.child_with_ancestor"() : () -> ()
        "test.finish"() : () -> ()
      }) : () -> ()
      "test.finish"() : () -> ()
    }) : () -> ()
    return
  }
}

// -----
module {
  func.func @failedHasAncestor_wrong_ancestor() {
    "some.op"() ({
      "test.child_with_ancestor"() : () -> ()
    }) : () -> ()
  }
}

// -----
module {
  func.func @succeededAncestorOneOf() {
    "test.parent"() ({
      "test.child_with_ancestor_one_of"() : () -> ()
      "test.finish"() : () -> ()
    }) : () -> ()
    return
  }
}

// -----
module {
  func.func @succeededAncestor1OneOf() {
    "test.parent1"() ({
      "test.child_with_ancestor_one_of"() : () -> ()
      "test.finish"() : () -> ()
    }) : () -> ()
    return
  }
}

// -----
module {
  func.func @succeededAncestorOneOf_indirect() {
    "test.parent1"() ({
      "some.intermediate_op"() ({
        "test.child_with_ancestor_one_of"() : () -> ()
        "test.finish"() : () -> ()
      }) : () -> ()
      "test.finish"() : () -> ()
    }) : () -> ()
    return
  }
}

// -----
module {
  func.func @failedAncestorOneOf_wrong_ancestor() {
    "some.otherop"() ({
      "test.child_with_ancestor_one_of"() : () -> ()
      "test.finish"() : () -> ()
    }) : () -> ()
  }
}

// -----
module {
  func.func @failedSingleBlockImplicitTerminator_empty_block() {
    "test.SingleBlockImplicitTerminator"() ({
    ^bb0:
    }) : () -> ()
  }
}

// -----
module {
  func.func @failedSingleBlockImplicitTerminator_too_many_blocks() {
    "test.SingleBlockImplicitTerminator"() ({
      "test.finish"() : () -> ()
    ^bb1:  // no predecessors
      "test.finish"() : () -> ()
    }) : () -> ()
  }
}

// -----
module {
  func.func @failedSingleBlockImplicitTerminator_missing_terminator() {
    "test.SingleBlockImplicitTerminator"() ({
      "test.non_existent_op"() : () -> ()
    }) : () -> ()
  }
}

// -----
module {
  func.func @failedMissingOperandSizeAttr(%arg0: i32) {
    "test.attr_sized_operands"(%arg0, %arg0, %arg0, %arg0) : (i32, i32, i32, i32) -> ()
  }
}

// -----
module {
  func.func @failedOperandSizeAttrWrongType(%arg0: i32) {
    "test.attr_sized_operands"(%arg0, %arg0, %arg0, %arg0) {operandSegmentSizes = 10 : i64} : (i32, i32, i32, i32) -> ()
  }
}

// -----
module {
  func.func @failedOperandSizeAttrWrongElementType(%arg0: i32) {
    "test.attr_sized_operands"(%arg0, %arg0, %arg0, %arg0) {operandSegmentSizes = array<i64: 1, 1, 1, 1>} : (i32, i32, i32, i32) -> ()
  }
}

// -----
module {
  func.func @failedOperandSizeAttrNegativeValue(%arg0: i32) {
    "test.attr_sized_operands"(%arg0, %arg0, %arg0, %arg0) {operandSegmentSizes = array<i32: 1, 1, -1, 1>} : (i32, i32, i32, i32) -> ()
  }
}

// -----
module {
  func.func @failedOperandSizeAttrWrongTotalSize(%arg0: i32) {
    "test.attr_sized_operands"(%arg0, %arg0, %arg0, %arg0) {operandSegmentSizes = array<i32: 0, 1, 1, 1>} : (i32, i32, i32, i32) -> ()
  }
}

// -----
module {
  func.func @failedOperandSizeAttrWrongCount(%arg0: i32) {
    "test.attr_sized_operands"(%arg0, %arg0, %arg0, %arg0) {operandSegmentSizes = array<i32: 2, 1, 1>} : (i32, i32, i32, i32) -> ()
  }
}

// -----
module {
  func.func @succeededOperandSizeAttr(%arg0: i32) {
    "test.attr_sized_operands"(%arg0, %arg0, %arg0, %arg0) {operandSegmentSizes = array<i32: 0, 2, 1, 1>} : (i32, i32, i32, i32) -> ()
    return
  }
}

// -----
module {
  func.func @failedMissingResultSizeAttr() {
    %0:4 = "test.attr_sized_results"() : () -> (i32, i32, i32, i32)
  }
}

// -----
module {
  func.func @failedResultSizeAttrWrongType() {
    %0:4 = "test.attr_sized_results"() {resultSegmentSizes = 10 : i64} : () -> (i32, i32, i32, i32)
  }
}

// -----
module {
  func.func @failedResultSizeAttrWrongElementType() {
    %0:4 = "test.attr_sized_results"() {resultSegmentSizes = array<i64: 1, 1, 1, 1>} : () -> (i32, i32, i32, i32)
  }
}

// -----
module {
  func.func @failedResultSizeAttrNegativeValue() {
    %0:4 = "test.attr_sized_results"() {resultSegmentSizes = array<i32: 1, 1, -1, 1>} : () -> (i32, i32, i32, i32)
  }
}

// -----
module {
  func.func @failedResultSizeAttrWrongTotalSize() {
    %0:4 = "test.attr_sized_results"() {resultSegmentSizes = array<i32: 0, 1, 1, 1>} : () -> (i32, i32, i32, i32)
  }
}

// -----
module {
  func.func @failedResultSizeAttrWrongCount() {
    %0:4 = "test.attr_sized_results"() {resultSegmentSizes = array<i32: 2, 1, 1>} : () -> (i32, i32, i32, i32)
  }
}

// -----
module {
  func.func @succeededResultSizeAttr() {
    %0:4 = "test.attr_sized_results"() {resultSegmentSizes = array<i32: 0, 2, 1, 1>} : () -> (i32, i32, i32, i32)
    return
  }
}

// -----
module {
  func.func @succeeded_type_traits() {
    %0 = "test.result_type_with_trait"() : () -> !test.test_type_with_trait
    return
  }
}

// -----
module {
  func.func @failed_type_traits() {
    %0 = "test.result_type_with_trait"() : () -> i32
    return
  }
}

// -----
module {
  func.func @succeeded_attr_traits() {
    "test.attr_with_trait"() {attr = #test.attr_with_trait} : () -> ()
    return
  }
}

// -----
module {
  func.func @failed_attr_traits() {
    "test.attr_with_trait"() {attr = 42 : i32} : () -> ()
    return
  }
}

