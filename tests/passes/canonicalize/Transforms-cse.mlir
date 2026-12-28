module {
  func.func @simple_constant() -> (i32, i32) {
    %c1_i32 = arith.constant 1 : i32
    return %c1_i32, %c1_i32 : i32, i32
  }
}

// -----
// the same
// -----
// the same
// -----
// the same
// -----
module {
  func.func @down_propagate() -> i32 {
    %c1_i32 = arith.constant 1 : i32
    return %c1_i32 : i32
  }
}

// -----
module {
  func.func @up_propagate() -> i32 {
    %c2_i32 = arith.constant 2 : i32
    return %c2_i32 : i32
  }
}

// -----
module {
  func.func @up_propagate_region() -> i32 {
    %0 = "foo.region"() ({
      %c2_i32 = arith.constant 2 : i32
      "foo.yield"(%c2_i32) : (i32) -> ()
    }) : () -> i32
    return %0 : i32
  }
}

// -----
// the same
// -----
// the same
// -----
// the same
// -----
// the same
// -----
module {
  func.func @cse_recursive_effects_success() -> (i32, i32, i32) {
    %c42_i32 = arith.constant 42 : i32
    %0 = "test.op_with_memread"() : () -> i32
    %1 = "test.op_with_memread"() : () -> i32
    return %0, %1, %c42_i32 : i32, i32, i32
  }
}

// -----
module {
  func.func @cse_recursive_effects_failure() -> (i32, i32, i32) {
    %c42_i32 = arith.constant 42 : i32
    %0 = "test.op_with_memread"() : () -> i32
    "test.op_with_memwrite"() : () -> ()
    %1 = "test.op_with_memread"() : () -> i32
    return %0, %1, %c42_i32 : i32, i32, i32
  }
}

// -----
// the same
// -----
// the same
// -----
// the same
// -----
// the same
// -----
// the same
// -----
// the same
// -----
// the same
