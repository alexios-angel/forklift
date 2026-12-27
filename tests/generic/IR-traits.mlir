"builtin.module"() ({
  "func.func"() <{function_type = (tensor<10x10xf32>, tensor<1xf32>, vector<1xf32>, tensor<1xi32>, f32) -> (), sym_name = "succeededSameOperandsElementType"}> ({
  ^bb0(%arg0: tensor<10x10xf32>, %arg1: tensor<1xf32>, %arg2: vector<1xf32>, %arg3: tensor<1xi32>, %arg4: f32):
    %0 = "test.same_operand_element_type"(%arg1, %arg1) : (tensor<1xf32>, tensor<1xf32>) -> tensor<1xi32>
    %1 = "test.same_operand_element_type"(%arg1, %arg0) : (tensor<1xf32>, tensor<10x10xf32>) -> tensor<1xi32>
    %2 = "test.same_operand_element_type"(%arg0, %arg2) : (tensor<10x10xf32>, vector<1xf32>) -> tensor<1xi32>
    %3 = "test.same_operand_element_type"(%arg2, %arg1) : (vector<1xf32>, tensor<1xf32>) -> tensor<1xi32>
    %4 = "test.same_operand_element_type"(%arg2, %arg1) : (vector<1xf32>, tensor<1xf32>) -> tensor<121xi32>
    %5 = "test.same_operand_element_type"(%arg4, %arg4) : (f32, f32) -> i32
    %6 = "test.same_operand_element_type"(%arg4, %arg1) : (f32, tensor<1xf32>) -> tensor<121xi32>
    %7 = "test.same_operand_element_type"(%arg4, %arg2) : (f32, vector<1xf32>) -> tensor<121xi32>
    %8 = "test.same_operand_element_type"(%arg4, %arg0) : (f32, tensor<10x10xf32>) -> tensor<121xi32>
    "func.return"() : () -> ()
  }) : () -> ()
}) : () -> ()

// -----
"builtin.module"() ({
  "func.func"() <{function_type = (tensor<1xf32>, tensor<1xi32>) -> (), sym_name = "failedSameOperandElementType"}> ({
  ^bb0(%arg0: tensor<1xf32>, %arg1: tensor<1xi32>):
    %0 = "test.same_operand_element_type"(%arg0, %arg1) : (tensor<1xf32>, tensor<1xi32>) -> tensor<1xf32>
  }) : () -> ()
}) : () -> ()

// -----
"builtin.module"() ({
  "func.func"() <{function_type = () -> (), sym_name = "failedSameOperandAndResultElementType_no_operands"}> ({
    %0 = "test.same_operand_element_type"() : () -> tensor<1xf32>
  }) : () -> ()
}) : () -> ()

// -----
"builtin.module"() ({
  "func.func"() <{function_type = (i32, f32) -> (), sym_name = "failedSameOperandElementType_scalar_type_mismatch"}> ({
  ^bb0(%arg0: i32, %arg1: f32):
    %0 = "test.same_operand_element_type"(%arg1, %arg0) : (f32, i32) -> tensor<1xf32>
  }) : () -> ()
}) : () -> ()

// -----
"builtin.module"() ({
  "func.func"() <{function_type = (tensor<10x10xf32>, tensor<1xf32>, vector<1xf32>, tensor<1xi32>, f32) -> (), sym_name = "succeededSameOperandAndResultElementType"}> ({
  ^bb0(%arg0: tensor<10x10xf32>, %arg1: tensor<1xf32>, %arg2: vector<1xf32>, %arg3: tensor<1xi32>, %arg4: f32):
    %0 = "test.same_operand_and_result_element_type"(%arg1, %arg1) : (tensor<1xf32>, tensor<1xf32>) -> tensor<1xf32>
    %1 = "test.same_operand_and_result_element_type"(%arg1, %arg0) : (tensor<1xf32>, tensor<10x10xf32>) -> tensor<1xf32>
    %2 = "test.same_operand_and_result_element_type"(%arg0, %arg2) : (tensor<10x10xf32>, vector<1xf32>) -> tensor<1xf32>
    %3 = "test.same_operand_and_result_element_type"(%arg2, %arg1) : (vector<1xf32>, tensor<1xf32>) -> tensor<1xf32>
    %4 = "test.same_operand_and_result_element_type"(%arg2, %arg1) : (vector<1xf32>, tensor<1xf32>) -> tensor<121xf32>
    %5 = "test.same_operand_and_result_element_type"(%arg4, %arg4) : (f32, f32) -> f32
    %6 = "test.same_operand_and_result_element_type"(%arg4, %arg1) : (f32, tensor<1xf32>) -> tensor<121xf32>
    %7 = "test.same_operand_and_result_element_type"(%arg4, %arg2) : (f32, vector<1xf32>) -> tensor<121xf32>
    %8 = "test.same_operand_and_result_element_type"(%arg4, %arg0) : (f32, tensor<10x10xf32>) -> tensor<121xf32>
    "func.return"() : () -> ()
  }) : () -> ()
}) : () -> ()

// -----
"builtin.module"() ({
  "func.func"() <{function_type = (tensor<1xf32>) -> (), sym_name = "failedSameOperandAndResultElementType_operand_result_mismatch"}> ({
  ^bb0(%arg0: tensor<1xf32>):
    %0 = "test.same_operand_and_result_element_type"(%arg0, %arg0) : (tensor<1xf32>, tensor<1xf32>) -> tensor<1xi32>
  }) : () -> ()
}) : () -> ()

// -----
"builtin.module"() ({
  "func.func"() <{function_type = (tensor<1xf32>, tensor<1xi32>) -> (), sym_name = "failedSameOperandAndResultElementType_operand_mismatch"}> ({
  ^bb0(%arg0: tensor<1xf32>, %arg1: tensor<1xi32>):
    %0 = "test.same_operand_and_result_element_type"(%arg0, %arg1) : (tensor<1xf32>, tensor<1xi32>) -> tensor<1xf32>
  }) : () -> ()
}) : () -> ()

// -----
"builtin.module"() ({
  "func.func"() <{function_type = (tensor<1xf32>) -> (), sym_name = "failedSameOperandAndResultElementType_result_mismatch"}> ({
  ^bb0(%arg0: tensor<1xf32>):
    %0:2 = "test.same_operand_and_result_element_type"(%arg0) : (tensor<1xf32>) -> (tensor<1xf32>, tensor<1xi32>)
  }) : () -> ()
}) : () -> ()

// -----
"builtin.module"() ({
  "func.func"() <{function_type = () -> (), sym_name = "failedSameOperandAndResultElementType_no_operands"}> ({
    %0 = "test.same_operand_and_result_element_type"() : () -> tensor<1xf32>
  }) : () -> ()
}) : () -> ()

// -----
"builtin.module"() ({
  "func.func"() <{function_type = (tensor<1xf32>) -> (), sym_name = "failedSameOperandAndResultElementType_no_results"}> ({
  ^bb0(%arg0: tensor<1xf32>):
    "test.same_operand_and_result_element_type"(%arg0) : (tensor<1xf32>) -> ()
  }) : () -> ()
}) : () -> ()

// -----
"builtin.module"() ({
  "func.func"() <{function_type = (tensor<10x10xf32>, tensor<1xf32>, memref<10x10xi32>, tensor<*xf32>) -> (), sym_name = "succeededSameOperandShape"}> ({
  ^bb0(%arg0: tensor<10x10xf32>, %arg1: tensor<1xf32>, %arg2: memref<10x10xi32>, %arg3: tensor<*xf32>):
    "test.same_operand_shape"(%arg1, %arg1) : (tensor<1xf32>, tensor<1xf32>) -> ()
    "test.same_operand_shape"(%arg0, %arg0) : (tensor<10x10xf32>, tensor<10x10xf32>) -> ()
    "test.same_operand_shape"(%arg1, %arg3) : (tensor<1xf32>, tensor<*xf32>) -> ()
    "test.same_operand_shape"(%arg0, %arg2) : (tensor<10x10xf32>, memref<10x10xi32>) -> ()
    "func.return"() : () -> ()
  }) : () -> ()
}) : () -> ()

// -----
"builtin.module"() ({
  "func.func"() <{function_type = (tensor<10x10xf32>, tensor<1xf32>) -> (), sym_name = "failedSameOperandShape_operand_mismatch"}> ({
  ^bb0(%arg0: tensor<10x10xf32>, %arg1: tensor<1xf32>):
    "test.same_operand_shape"(%arg1, %arg0) : (tensor<1xf32>, tensor<10x10xf32>) -> ()
  }) : () -> ()
}) : () -> ()

// -----
"builtin.module"() ({
  "func.func"() <{function_type = () -> (), sym_name = "failedSameOperandShape_no_operands"}> ({
    "test.same_operand_shape"() : () -> ()
  }) : () -> ()
}) : () -> ()

// -----
"builtin.module"() ({
  "func.func"() <{function_type = (tensor<10x10xf32>, tensor<1xf32>, tensor<*xf32>, tensor<?xf32>) -> (), sym_name = "succeededSameOperandAndResultShape"}> ({
  ^bb0(%arg0: tensor<10x10xf32>, %arg1: tensor<1xf32>, %arg2: tensor<*xf32>, %arg3: tensor<?xf32>):
    %0 = "test.same_operand_and_result_shape"(%arg1, %arg1) : (tensor<1xf32>, tensor<1xf32>) -> tensor<1xf32>
    %1 = "test.same_operand_and_result_shape"(%arg0, %arg0) : (tensor<10x10xf32>, tensor<10x10xf32>) -> tensor<10x10xf32>
    %2 = "test.same_operand_and_result_shape"(%arg1, %arg2) : (tensor<1xf32>, tensor<*xf32>) -> tensor<1xf32>
    %3 = "test.same_operand_and_result_shape"(%arg1, %arg3) : (tensor<1xf32>, tensor<?xf32>) -> tensor<1xf32>
    %4 = "test.same_operand_and_result_shape"(%arg1, %arg3) : (tensor<1xf32>, tensor<?xf32>) -> memref<1xf32>
    "func.return"() : () -> ()
  }) : () -> ()
}) : () -> ()

// -----
"builtin.module"() ({
  "func.func"() <{function_type = (tensor<10x10xf32>, tensor<1xf32>) -> (), sym_name = "failedSameOperandAndResultShape_operand_result_mismatch"}> ({
  ^bb0(%arg0: tensor<10x10xf32>, %arg1: tensor<1xf32>):
    %0 = "test.same_operand_and_result_shape"(%arg1, %arg0) : (tensor<1xf32>, tensor<10x10xf32>) -> tensor<10x10xf32>
  }) : () -> ()
}) : () -> ()

// -----
"builtin.module"() ({
  "func.func"() <{function_type = (tensor<10xf32>, tensor<?xf32>) -> (), sym_name = "failedSameOperandAndResultShape_operand_result_mismatch"}> ({
  ^bb0(%arg0: tensor<10xf32>, %arg1: tensor<?xf32>):
    %0 = "test.same_operand_and_result_shape"(%arg1, %arg0) : (tensor<?xf32>, tensor<10xf32>) -> tensor<3xf32>
  }) : () -> ()
}) : () -> ()

// -----
"builtin.module"() ({
  "func.func"() <{function_type = () -> (), sym_name = "failedSameOperandAndResultShape_no_operands"}> ({
    %0 = "test.same_operand_and_result_shape"() : () -> tensor<1xf32>
  }) : () -> ()
}) : () -> ()

// -----
"builtin.module"() ({
  "func.func"() <{function_type = (tensor<1xf32>) -> (), sym_name = "failedSameOperandAndResultShape_no_operands"}> ({
  ^bb0(%arg0: tensor<1xf32>):
    "test.same_operand_and_result_shape"(%arg0) : (tensor<1xf32>) -> ()
  }) : () -> ()
}) : () -> ()

// -----
"builtin.module"() ({
  "func.func"() <{function_type = (tensor<10x10xf32>, tensor<1xf32>, tensor<*xf32>, tensor<?xf32>, i32) -> (), sym_name = "succeededSameOperandAndResultType"}> ({
  ^bb0(%arg0: tensor<10x10xf32>, %arg1: tensor<1xf32>, %arg2: tensor<*xf32>, %arg3: tensor<?xf32>, %arg4: i32):
    %0 = "test.same_operand_and_result_type"(%arg1, %arg1) : (tensor<1xf32>, tensor<1xf32>) -> tensor<1xf32>
    %1 = "test.same_operand_and_result_type"(%arg0, %arg0) : (tensor<10x10xf32>, tensor<10x10xf32>) -> tensor<10x10xf32>
    %2 = "test.same_operand_and_result_type"(%arg1, %arg2) : (tensor<1xf32>, tensor<*xf32>) -> tensor<1xf32>
    %3 = "test.same_operand_and_result_type"(%arg1, %arg3) : (tensor<1xf32>, tensor<?xf32>) -> tensor<1xf32>
    %4 = "test.same_operand_and_result_type"(%arg4, %arg4) : (i32, i32) -> i32
    "func.return"() : () -> ()
  }) : () -> ()
}) : () -> ()

// -----
"builtin.module"() ({
  "func.func"() <{function_type = (tensor<10xf32>, tensor<20xf32>) -> (), sym_name = "failedSameOperandAndResultType_operand_result_mismatch"}> ({
  ^bb0(%arg0: tensor<10xf32>, %arg1: tensor<20xf32>):
    %0 = "test.same_operand_and_result_type"(%arg0, %arg1) : (tensor<10xf32>, tensor<20xf32>) -> tensor<10xf32>
    "func.return"() : () -> ()
  }) : () -> ()
}) : () -> ()

// -----
"builtin.module"() ({
  "func.func"() <{function_type = (tensor<10xf32>, tensor<10xf32>) -> (), sym_name = "failedSameOperandAndResultType_encoding_mismatch"}> ({
  ^bb0(%arg0: tensor<10xf32>, %arg1: tensor<10xf32>):
    %0 = "test.same_operand_and_result_type"(%arg0, %arg1) : (tensor<10xf32>, tensor<10xf32>) -> tensor<10xf32, "enc">
    "func.return"() : () -> ()
  }) : () -> ()
}) : () -> ()

// -----
"builtin.module"() ({
  "func.func"() <{function_type = (tensor<?xf32>, tensor<*xf32>) -> (), sym_name = "failedElementwiseMappable_different_rankedness"}> ({
  ^bb0(%arg0: tensor<?xf32>, %arg1: tensor<*xf32>):
    %0 = "test.elementwise_mappable"(%arg0, %arg1) : (tensor<?xf32>, tensor<*xf32>) -> tensor<*xf32>
    "func.return"() : () -> ()
  }) : () -> ()
}) : () -> ()

// -----
"builtin.module"() ({
  "func.func"() <{function_type = (tensor<?xf32>, tensor<?x?xf32>) -> (), sym_name = "failedElementwiseMappable_different_rank"}> ({
  ^bb0(%arg0: tensor<?xf32>, %arg1: tensor<?x?xf32>):
    %0 = "test.elementwise_mappable"(%arg0, %arg1) : (tensor<?xf32>, tensor<?x?xf32>) -> tensor<?x?xf32>
    "func.return"() : () -> ()
  }) : () -> ()
}) : () -> ()

// -----
"builtin.module"() ({
  "func.func"() <{function_type = (tensor<?xf32>, tensor<5xf32>) -> (), sym_name = "elementwiseMappable_dynamic_shapes"}> ({
  ^bb0(%arg0: tensor<?xf32>, %arg1: tensor<5xf32>):
    %0 = "test.elementwise_mappable"(%arg0, %arg1) : (tensor<?xf32>, tensor<5xf32>) -> tensor<?xf32>
    "func.return"() : () -> ()
  }) : () -> ()
}) : () -> ()

// -----
"builtin.module"() ({
  "func.func"() <{function_type = (vector<2xf32>, tensor<2xf32>) -> (), sym_name = "failedElementwiseMappable_different_base_type"}> ({
  ^bb0(%arg0: vector<2xf32>, %arg1: tensor<2xf32>):
    %0 = "test.elementwise_mappable"(%arg0, %arg1) : (vector<2xf32>, tensor<2xf32>) -> tensor<2xf32>
    "func.return"() : () -> ()
  }) : () -> ()
}) : () -> ()

// -----
"builtin.module"() ({
  "func.func"() <{function_type = (vector<2xf32>) -> (), sym_name = "failedElementwiseMappable_non_scalar_output"}> ({
  ^bb0(%arg0: vector<2xf32>):
    %0 = "test.elementwise_mappable"(%arg0) : (vector<2xf32>) -> f32
    "func.return"() : () -> ()
  }) : () -> ()
}) : () -> ()

// -----
"builtin.module"() ({
  "func.func"() <{function_type = (f32) -> (), sym_name = "failedElementwiseMappable_non_scalar_result_all_scalar_input"}> ({
  ^bb0(%arg0: f32):
    %0 = "test.elementwise_mappable"(%arg0) : (f32) -> tensor<f32>
    "func.return"() : () -> ()
  }) : () -> ()
}) : () -> ()

// -----
"builtin.module"() ({
  "func.func"() <{function_type = (tensor<10xf32>) -> (), sym_name = "failedElementwiseMappable_mixed_scalar_non_scalar_results"}> ({
  ^bb0(%arg0: tensor<10xf32>):
    %0:2 = "test.elementwise_mappable"(%arg0) : (tensor<10xf32>) -> (f32, tensor<10xf32>)
    "func.return"() : () -> ()
  }) : () -> ()
}) : () -> ()

// -----
"builtin.module"() ({
  "func.func"() <{function_type = (tensor<10xf32>) -> (), sym_name = "failedElementwiseMappable_zero_results"}> ({
  ^bb0(%arg0: tensor<10xf32>):
    "test.elementwise_mappable"(%arg0) : (tensor<10xf32>) -> ()
    "func.return"() : () -> ()
  }) : () -> ()
}) : () -> ()

// -----
"builtin.module"() ({
  "func.func"() <{function_type = () -> (), sym_name = "failedElementwiseMappable_zero_operands"}> ({
    %0 = "test.elementwise_mappable"() : () -> tensor<6xf32>
    "func.return"() : () -> ()
  }) : () -> ()
}) : () -> ()

// -----
"builtin.module"() ({
  "func.func"() <{function_type = (vector<2xf32>) -> (), sym_name = "succeededElementwiseMappable"}> ({
  ^bb0(%arg0: vector<2xf32>):
    %0 = "test.elementwise_mappable"(%arg0) : (vector<2xf32>) -> vector<2xf16>
    "func.return"() : () -> ()
  }) : () -> ()
}) : () -> ()

// -----
"builtin.module"() ({
  "func.func"() <{function_type = () -> (), sym_name = "failedHasParent_wrong_parent"}> ({
    "some.op"() ({
      "test.child"() : () -> ()
    }) : () -> ()
  }) : () -> ()
}) : () -> ()

// -----
"builtin.module"() ({
  "func.func"() <{function_type = () -> (), sym_name = "succeededParentOneOf"}> ({
    "test.parent"() ({
      "test.child_with_parent_one_of"() : () -> ()
      "test.finish"() : () -> ()
    }) : () -> ()
    "func.return"() : () -> ()
  }) : () -> ()
}) : () -> ()

// -----
"builtin.module"() ({
  "func.func"() <{function_type = () -> (), sym_name = "succeededParent1OneOf"}> ({
    "test.parent1"() ({
      "test.child_with_parent_one_of"() : () -> ()
      "test.finish"() : () -> ()
    }) : () -> ()
    "func.return"() : () -> ()
  }) : () -> ()
}) : () -> ()

// -----
"builtin.module"() ({
  "func.func"() <{function_type = () -> (), sym_name = "failedParentOneOf_wrong_parent1"}> ({
    "some.otherop"() ({
      "test.child_with_parent_one_of"() : () -> ()
      "test.finish"() : () -> ()
    }) : () -> ()
  }) : () -> ()
}) : () -> ()

// -----
"builtin.module"() ({
  "func.func"() <{function_type = () -> (), sym_name = "succeededHasAncestor_direct_parent"}> ({
    "test.parent"() ({
      "test.child_with_ancestor"() : () -> ()
      "test.finish"() : () -> ()
    }) : () -> ()
    "func.return"() : () -> ()
  }) : () -> ()
}) : () -> ()

// -----
"builtin.module"() ({
  "func.func"() <{function_type = () -> (), sym_name = "succeededHasAncestor_indirect"}> ({
    "test.parent"() ({
      "some.intermediate_op"() ({
        "test.child_with_ancestor"() : () -> ()
        "test.finish"() : () -> ()
      }) : () -> ()
      "test.finish"() : () -> ()
    }) : () -> ()
    "func.return"() : () -> ()
  }) : () -> ()
}) : () -> ()

// -----
"builtin.module"() ({
  "func.func"() <{function_type = () -> (), sym_name = "failedHasAncestor_wrong_ancestor"}> ({
    "some.op"() ({
      "test.child_with_ancestor"() : () -> ()
    }) : () -> ()
  }) : () -> ()
}) : () -> ()

// -----
"builtin.module"() ({
  "func.func"() <{function_type = () -> (), sym_name = "succeededAncestorOneOf"}> ({
    "test.parent"() ({
      "test.child_with_ancestor_one_of"() : () -> ()
      "test.finish"() : () -> ()
    }) : () -> ()
    "func.return"() : () -> ()
  }) : () -> ()
}) : () -> ()

// -----
"builtin.module"() ({
  "func.func"() <{function_type = () -> (), sym_name = "succeededAncestor1OneOf"}> ({
    "test.parent1"() ({
      "test.child_with_ancestor_one_of"() : () -> ()
      "test.finish"() : () -> ()
    }) : () -> ()
    "func.return"() : () -> ()
  }) : () -> ()
}) : () -> ()

// -----
"builtin.module"() ({
  "func.func"() <{function_type = () -> (), sym_name = "succeededAncestorOneOf_indirect"}> ({
    "test.parent1"() ({
      "some.intermediate_op"() ({
        "test.child_with_ancestor_one_of"() : () -> ()
        "test.finish"() : () -> ()
      }) : () -> ()
      "test.finish"() : () -> ()
    }) : () -> ()
    "func.return"() : () -> ()
  }) : () -> ()
}) : () -> ()

// -----
"builtin.module"() ({
  "func.func"() <{function_type = () -> (), sym_name = "failedAncestorOneOf_wrong_ancestor"}> ({
    "some.otherop"() ({
      "test.child_with_ancestor_one_of"() : () -> ()
      "test.finish"() : () -> ()
    }) : () -> ()
  }) : () -> ()
}) : () -> ()

// -----
"builtin.module"() ({
  "func.func"() <{function_type = () -> (), sym_name = "failedSingleBlockImplicitTerminator_empty_block"}> ({
    "test.SingleBlockImplicitTerminator"() ({
    ^bb0:
    }) : () -> ()
  }) : () -> ()
}) : () -> ()

// -----
"builtin.module"() ({
  "func.func"() <{function_type = () -> (), sym_name = "failedSingleBlockImplicitTerminator_too_many_blocks"}> ({
    "test.SingleBlockImplicitTerminator"() ({
      "test.finish"() : () -> ()
    ^bb1:  // no predecessors
      "test.finish"() : () -> ()
    }) : () -> ()
  }) : () -> ()
}) : () -> ()

// -----
"builtin.module"() ({
  "func.func"() <{function_type = () -> (), sym_name = "failedSingleBlockImplicitTerminator_missing_terminator"}> ({
    "test.SingleBlockImplicitTerminator"() ({
      "test.non_existent_op"() : () -> ()
    }) : () -> ()
  }) : () -> ()
}) : () -> ()

// -----
"builtin.module"() ({
  "test.symbol"() : () -> ()
}) : () -> ()

// -----
"builtin.module"() ({
  "test.symbol"() <{sym_name = "foo_2", sym_visibility}> : () -> ()
}) : () -> ()

// -----
"builtin.module"() ({
  "test.symbol"() {sym_name = "foo_2", sym_visibility = "foo"} : () -> ()
}) : () -> ()

// -----
"builtin.module"() ({
  "test.symbol"() {sym_name = "foo_3", sym_visibility = "nested"} : () -> ()
  "test.symbol"() {sym_name = "foo_4", sym_visibility = "private"} : () -> ()
  "test.symbol"() {sym_name = "foo_5", sym_visibility = "public"} : () -> ()
  "test.symbol"() {sym_name = "foo_6"} : () -> ()
}) : () -> ()

// -----
"builtin.module"() ({
  "test.symbol_scope"() ({
    "func.func"() <{function_type = () -> (), sym_name = "foo", sym_visibility = "private"}> ({
    }) : () -> ()
    "test.finish"() : () -> ()
  }) : () -> ()
  "func.func"() <{function_type = () -> (), sym_name = "foo", sym_visibility = "private"}> ({
  }) : () -> ()
}) : () -> ()

// -----
"builtin.module"() ({
  "test.symbol_scope"() ({
    "test.finish"() : () -> ()
  ^bb1:  // no predecessors
    "test.finish"() : () -> ()
  }) : () -> ()
}) : () -> ()

// -----
"builtin.module"() ({
  "func.func"() <{function_type = (i32) -> (), sym_name = "failedMissingOperandSizeAttr"}> ({
  ^bb0(%arg0: i32):
    "test.attr_sized_operands"(%arg0, %arg0, %arg0, %arg0) : (i32, i32, i32, i32) -> ()
  }) : () -> ()
}) : () -> ()

// -----
"builtin.module"() ({
  "func.func"() <{function_type = (i32) -> (), sym_name = "failedOperandSizeAttrWrongType"}> ({
  ^bb0(%arg0: i32):
    "test.attr_sized_operands"(%arg0, %arg0, %arg0, %arg0) {operandSegmentSizes = 10 : i64} : (i32, i32, i32, i32) -> ()
  }) : () -> ()
}) : () -> ()

// -----
"builtin.module"() ({
  "func.func"() <{function_type = (i32) -> (), sym_name = "failedOperandSizeAttrWrongElementType"}> ({
  ^bb0(%arg0: i32):
    "test.attr_sized_operands"(%arg0, %arg0, %arg0, %arg0) {operandSegmentSizes = array<i64: 1, 1, 1, 1>} : (i32, i32, i32, i32) -> ()
  }) : () -> ()
}) : () -> ()

// -----
"builtin.module"() ({
  "func.func"() <{function_type = (i32) -> (), sym_name = "failedOperandSizeAttrNegativeValue"}> ({
  ^bb0(%arg0: i32):
    "test.attr_sized_operands"(%arg0, %arg0, %arg0, %arg0) {operandSegmentSizes = array<i32: 1, 1, -1, 1>} : (i32, i32, i32, i32) -> ()
  }) : () -> ()
}) : () -> ()

// -----
"builtin.module"() ({
  "func.func"() <{function_type = (i32) -> (), sym_name = "failedOperandSizeAttrWrongTotalSize"}> ({
  ^bb0(%arg0: i32):
    "test.attr_sized_operands"(%arg0, %arg0, %arg0, %arg0) {operandSegmentSizes = array<i32: 0, 1, 1, 1>} : (i32, i32, i32, i32) -> ()
  }) : () -> ()
}) : () -> ()

// -----
"builtin.module"() ({
  "func.func"() <{function_type = (i32) -> (), sym_name = "failedOperandSizeAttrWrongCount"}> ({
  ^bb0(%arg0: i32):
    "test.attr_sized_operands"(%arg0, %arg0, %arg0, %arg0) {operandSegmentSizes = array<i32: 2, 1, 1>} : (i32, i32, i32, i32) -> ()
  }) : () -> ()
}) : () -> ()

// -----
"builtin.module"() ({
  "func.func"() <{function_type = (i32) -> (), sym_name = "succeededOperandSizeAttr"}> ({
  ^bb0(%arg0: i32):
    "test.attr_sized_operands"(%arg0, %arg0, %arg0, %arg0) {operandSegmentSizes = array<i32: 0, 2, 1, 1>} : (i32, i32, i32, i32) -> ()
    "func.return"() : () -> ()
  }) : () -> ()
}) : () -> ()

// -----
"builtin.module"() ({
  "func.func"() <{function_type = () -> (), sym_name = "failedMissingResultSizeAttr"}> ({
    %0:4 = "test.attr_sized_results"() : () -> (i32, i32, i32, i32)
  }) : () -> ()
}) : () -> ()

// -----
"builtin.module"() ({
  "func.func"() <{function_type = () -> (), sym_name = "failedResultSizeAttrWrongType"}> ({
    %0:4 = "test.attr_sized_results"() {resultSegmentSizes = 10 : i64} : () -> (i32, i32, i32, i32)
  }) : () -> ()
}) : () -> ()

// -----
"builtin.module"() ({
  "func.func"() <{function_type = () -> (), sym_name = "failedResultSizeAttrWrongElementType"}> ({
    %0:4 = "test.attr_sized_results"() {resultSegmentSizes = array<i64: 1, 1, 1, 1>} : () -> (i32, i32, i32, i32)
  }) : () -> ()
}) : () -> ()

// -----
"builtin.module"() ({
  "func.func"() <{function_type = () -> (), sym_name = "failedResultSizeAttrNegativeValue"}> ({
    %0:4 = "test.attr_sized_results"() {resultSegmentSizes = array<i32: 1, 1, -1, 1>} : () -> (i32, i32, i32, i32)
  }) : () -> ()
}) : () -> ()

// -----
"builtin.module"() ({
  "func.func"() <{function_type = () -> (), sym_name = "failedResultSizeAttrWrongTotalSize"}> ({
    %0:4 = "test.attr_sized_results"() {resultSegmentSizes = array<i32: 0, 1, 1, 1>} : () -> (i32, i32, i32, i32)
  }) : () -> ()
}) : () -> ()

// -----
"builtin.module"() ({
  "func.func"() <{function_type = () -> (), sym_name = "failedResultSizeAttrWrongCount"}> ({
    %0:4 = "test.attr_sized_results"() {resultSegmentSizes = array<i32: 2, 1, 1>} : () -> (i32, i32, i32, i32)
  }) : () -> ()
}) : () -> ()

// -----
"builtin.module"() ({
  "func.func"() <{function_type = () -> (), sym_name = "succeededResultSizeAttr"}> ({
    %0:4 = "test.attr_sized_results"() {resultSegmentSizes = array<i32: 0, 2, 1, 1>} : () -> (i32, i32, i32, i32)
    "func.return"() : () -> ()
  }) : () -> ()
}) : () -> ()

// -----
"builtin.module"() ({
  "func.func"() <{function_type = () -> (), sym_name = "succeeded_type_traits"}> ({
    %0 = "test.result_type_with_trait"() : () -> !test.test_type_with_trait
    "func.return"() : () -> ()
  }) : () -> ()
}) : () -> ()

// -----
"builtin.module"() ({
  "func.func"() <{function_type = () -> (), sym_name = "failed_type_traits"}> ({
    %0 = "test.result_type_with_trait"() : () -> i32
    "func.return"() : () -> ()
  }) : () -> ()
}) : () -> ()

// -----
"builtin.module"() ({
  "func.func"() <{function_type = () -> (), sym_name = "succeeded_attr_traits"}> ({
    "test.attr_with_trait"() {attr = #test.attr_with_trait} : () -> ()
    "func.return"() : () -> ()
  }) : () -> ()
}) : () -> ()

// -----
"builtin.module"() ({
  "func.func"() <{function_type = () -> (), sym_name = "failed_attr_traits"}> ({
    "test.attr_with_trait"() {attr = 42 : i32} : () -> ()
    "func.return"() : () -> ()
  }) : () -> ()
}) : () -> ()

