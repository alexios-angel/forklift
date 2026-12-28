module {
  func.func private @func_external()
  func.func @func_with_arg(%arg0: i32) -> i32 {
    %0 = arith.addi %arg0, %arg0 : i32
    return %0 : i32
  }
}

// -----
// the same
// -----
module {
  func.func private @func_external()
  func.func @func_with_multi_return(%arg0: i1) -> i32 {
    %c55_i32 = arith.constant 55 : i32
    %c0_i32 = arith.constant 0 : i32
    cf.cond_br %arg0, ^bb1, ^bb2
  ^bb1:  // pred: ^bb0
    return %c0_i32 : i32
  ^bb2:  // pred: ^bb0
    return %c55_i32 : i32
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
// -----
// the same
// -----
module {
  func.func private @func_external()
  func.func @convert_callee_fn_multiblock() -> i32 {
    %c0_i32 = arith.constant 0 : i32
    return %c0_i32 : i32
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
  func.func private @func_external()
  func.func @func_with_block_args_location(%arg0: i32) {
    "test.foo"(%arg0) : (i32) -> ()
    return
  }
}

// -----
module {
  func.func private @func_external()
  func.func @func_with_multiple_blocks(%arg0: i32) {
    "test.foo"(%arg0) : (i32) -> ()
    return
  }
}

// -----
// the same
// -----
// the same
// -----
module {
  func.func @inline_functional_region_multiblock(%arg0: i32) -> i32 {
    %0 = "test.functional_region_op"() ({
    ^bb0(%arg1: i32):
      %2 = arith.addi %arg1, %arg1 : i32
      %3 = arith.addi %2, %2 : i32
      "test.return"(%3) : (i32) -> ()
    }) : () -> ((i32) -> i32)
    %1 = call_indirect %0(%arg0) : (i32) -> i32
    return %1 : i32
  }
}

