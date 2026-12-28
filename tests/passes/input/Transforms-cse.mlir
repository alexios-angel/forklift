module {
  func.func @simple_constant() -> (i32, i32) {
    %c1_i32 = arith.constant 1 : i32
    %c1_i32_0 = arith.constant 1 : i32
    return %c1_i32, %c1_i32_0 : i32, i32
  }
}

// -----
module {
  func.func @many(%arg0: f32, %arg1: f32) -> f32 {
    %0 = arith.addf %arg0, %arg1 : f32
    %1 = arith.addf %arg0, %arg1 : f32
    %2 = arith.addf %arg0, %arg1 : f32
    %3 = arith.addf %arg0, %arg1 : f32
    %4 = arith.addf %0, %1 : f32
    %5 = arith.addf %2, %3 : f32
    %6 = arith.addf %0, %2 : f32
    %7 = arith.addf %4, %5 : f32
    %8 = arith.addf %5, %6 : f32
    %9 = arith.addf %7, %8 : f32
    return %9 : f32
  }
}

// -----
module {
  func.func @different_ops() -> (i32, i32) {
    %c0_i32 = arith.constant 0 : i32
    %c1_i32 = arith.constant 1 : i32
    return %c0_i32, %c1_i32 : i32, i32
  }
}

// -----
module {
  func.func @different_attributes(%arg0: index, %arg1: index) -> (i1, i1, i1) {
    %0 = arith.cmpi slt, %arg0, %arg1 : index
    %1 = arith.cmpi ne, %arg0, %arg1 : index
    %2 = arith.cmpi ne, %arg0, %arg1 : index
    return %0, %1, %2 : i1, i1, i1
  }
}

// -----
module {
  func.func @down_propagate() -> i32 {
    %c1_i32 = arith.constant 1 : i32
    %true = arith.constant true
    cf.cond_br %true, ^bb1, ^bb2(%c1_i32 : i32)
  ^bb1:  // pred: ^bb0
    %c1_i32_0 = arith.constant 1 : i32
    cf.br ^bb2(%c1_i32_0 : i32)
  ^bb2(%0: i32):  // 2 preds: ^bb0, ^bb1
    return %0 : i32
  }
}

// -----
module {
  func.func @up_propagate() -> i32 {
    %c0_i32 = arith.constant 0 : i32
    %true = arith.constant true
    cf.cond_br %true, ^bb1, ^bb2(%c0_i32 : i32)
  ^bb1:  // pred: ^bb0
    %c1_i32 = arith.constant 1 : i32
    cf.br ^bb2(%c1_i32 : i32)
  ^bb2(%0: i32):  // 2 preds: ^bb0, ^bb1
    %c1_i32_0 = arith.constant 1 : i32
    %1 = arith.addi %0, %c1_i32_0 : i32
    return %1 : i32
  }
}

// -----
module {
  func.func @up_propagate_region() -> i32 {
    %0 = "foo.region"() ({
      %c0_i32 = arith.constant 0 : i32
      %true = arith.constant true
      cf.cond_br %true, ^bb1, ^bb2(%c0_i32 : i32)
    ^bb1:  // pred: ^bb0
      %c1_i32 = arith.constant 1 : i32
      cf.br ^bb2(%c1_i32 : i32)
    ^bb2(%1: i32):  // 2 preds: ^bb0, ^bb1
      %c1_i32_0 = arith.constant 1 : i32
      %2 = arith.addi %1, %c1_i32_0 : i32
      "foo.yield"(%2) : (i32) -> ()
    }) : () -> i32
    return %0 : i32
  }
}

// -----
module {
  func.func @nested_isolated() -> i32 {
    %c1_i32 = arith.constant 1 : i32
    builtin.module {
      func.func @nested_func() {
        %c1_i32_0 = arith.constant 1 : i32
        "foo.yield"(%c1_i32_0) : (i32) -> ()
      }
    }
    "foo.region"() ({
      %c1_i32_0 = arith.constant 1 : i32
      "foo.yield"(%c1_i32_0) : (i32) -> ()
    }) : () -> ()
    return %c1_i32 : i32
  }
}

// -----
module {
  func.func @remove_direct_duplicated_read_op() -> i32 {
    %0 = "test.op_with_memread"() : () -> i32
    %1 = "test.op_with_memread"() : () -> i32
    %2 = arith.addi %0, %1 : i32
    return %2 : i32
  }
}

// -----
module {
  func.func @remove_multiple_duplicated_read_op() -> i64 {
    %0 = "test.op_with_memread"() : () -> i64
    %1 = "test.op_with_memread"() : () -> i64
    %2 = arith.addi %0, %1 : i64
    %3 = "test.op_with_memread"() : () -> i64
    %4 = arith.addi %2, %3 : i64
    %5 = "test.op_with_memread"() : () -> i64
    %6 = arith.addi %4, %5 : i64
    return %6 : i64
  }
}

// -----
module {
  func.func @dont_remove_duplicated_read_op_with_sideeffecting() -> i32 {
    %0 = "test.op_with_memread"() : () -> i32
    "test.op_with_memwrite"() : () -> ()
    %1 = "test.op_with_memread"() : () -> i32
    %2 = arith.addi %0, %1 : i32
    return %2 : i32
  }
}

// -----
module {
  func.func @cse_recursive_effects_success() -> (i32, i32, i32) {
    %0 = "test.op_with_memread"() : () -> i32
    %true = arith.constant true
    %1 = scf.if %true -> (i32) {
      %c42_i32 = arith.constant 42 : i32
      scf.yield %c42_i32 : i32
    } else {
      %c24_i32 = arith.constant 24 : i32
      scf.yield %c24_i32 : i32
    }
    %2 = "test.op_with_memread"() : () -> i32
    return %0, %2, %1 : i32, i32, i32
  }
}

// -----
module {
  func.func @cse_recursive_effects_failure() -> (i32, i32, i32) {
    %0 = "test.op_with_memread"() : () -> i32
    %true = arith.constant true
    %1 = scf.if %true -> (i32) {
      "test.op_with_memwrite"() : () -> ()
      %c42_i32 = arith.constant 42 : i32
      scf.yield %c42_i32 : i32
    } else {
      %c24_i32 = arith.constant 24 : i32
      scf.yield %c24_i32 : i32
    }
    %2 = "test.op_with_memread"() : () -> i32
    return %0, %2, %1 : i32, i32, i32
  }
}

// -----
module {
  func.func @cse_non_addressable_write_blocks_non_pointer_read() -> i32 {
    %0 = "test.op_with_memread"() : () -> i32
    %1 = "test.side_effect_op"() {effects = [{effect = "write", test_nonaddressable_resource}]} : () -> i32
    %2 = "test.op_with_memread"() : () -> i32
    %3 = arith.addi %0, %2 : i32
    return %3 : i32
  }
}

// -----
module {
  func.func @cse_non_addressable_write_does_not_block_pointer_read() -> i32 {
    %0 = "test.side_effect_op"() {effects = [{effect = "read", on_result}]} : () -> i32
    %1 = "test.side_effect_op"() {effects = [{effect = "write", test_nonaddressable_resource}]} : () -> i32
    %2 = "test.side_effect_op"() {effects = [{effect = "read", on_result}]} : () -> i32
    %3 = arith.addi %0, %2 : i32
    return %3 : i32
  }
}

// -----
module {
  func.func @cse_reads_on_same_nonaddressable_resource() -> i32 {
    %0 = "test.side_effect_op"() {effects = [{effect = "read", test_nonaddressable_resource}]} : () -> i32
    %1 = "test.side_effect_op"() {effects = [{effect = "read", test_nonaddressable_resource}]} : () -> i32
    %2 = arith.addi %0, %1 : i32
    return %2 : i32
  }
}

// -----
module {
  func.func @cse_write_same_nonaddressable_resource_blocks() -> i32 {
    %0 = "test.side_effect_op"() {effects = [{effect = "read", test_nonaddressable_resource}]} : () -> i32
    %1 = "test.side_effect_op"() {effects = [{effect = "write", test_nonaddressable_resource}]} : () -> i32
    %2 = "test.side_effect_op"() {effects = [{effect = "read", test_nonaddressable_resource}]} : () -> i32
    %3 = arith.addi %0, %2 : i32
    return %3 : i32
  }
}

// -----
module {
  func.func @cse_write_disjoint_nonaddressable_subresource_allows() -> i32 {
    %0 = "test.side_effect_op"() {effects = [{effect = "read", test_nonaddressable_resource_a}]} : () -> i32
    %1 = "test.side_effect_op"() {effects = [{effect = "write", test_nonaddressable_resource_b}]} : () -> i32
    %2 = "test.side_effect_op"() {effects = [{effect = "read", test_nonaddressable_resource_a}]} : () -> i32
    %3 = arith.addi %0, %2 : i32
    return %3 : i32
  }
}

// -----
module {
  func.func @cse_addressable_custom_resource_write_blocks() -> i32 {
    %0 = "test.op_with_memread"() : () -> i32
    %1 = "test.side_effect_op"() {effects = [{effect = "write", test_resource}]} : () -> i32
    %2 = "test.op_with_memread"() : () -> i32
    %3 = arith.addi %0, %2 : i32
    return %3 : i32
  }
}

// -----
module {
  func.func @cse_pointer_write_does_not_block_non_addressable_read() -> i32 {
    %0 = "test.side_effect_op"() {effects = [{effect = "read", test_nonaddressable_resource}]} : () -> i32
    %1 = "test.side_effect_op"() {effects = [{effect = "write", on_result}]} : () -> i32
    %2 = "test.side_effect_op"() {effects = [{effect = "read", test_nonaddressable_resource}]} : () -> i32
    %3 = arith.addi %0, %2 : i32
    return %3 : i32
  }
}

