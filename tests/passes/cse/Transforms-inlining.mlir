module {
  func.func private @func_external()
  func.func @func_with_arg(%arg0: i32) -> i32 {
    %0 = arith.addi %arg0, %arg0 : i32
    %1 = builtin.unrealized_conversion_cast %0 : i32 to i64
    %2 = builtin.unrealized_conversion_cast %1 : i64 to i32
    return %2 : i32
  }
}

// -----
module {
  func.func private @func_external()
  func.func @non_inlinable_func_with_arg(%arg0: i32) -> i32 attributes {no_inline} {
    %0 = arith.addi %arg0, %arg0 : i32
    return %0 : i32
  }
}

// -----
module {
  func.func private @func_external()
  func.func @func_with_multi_return(%arg0: i1) -> i32 {
    cf.cond_br %arg0, ^bb1, ^bb2
  ^bb1:  // pred: ^bb0
    %c0_i32 = arith.constant 0 : i32
    return %c0_i32 : i32
  ^bb2:  // pred: ^bb0
    %c55_i32 = arith.constant 55 : i32
    return %c55_i32 : i32
  }
}

// -----
module {
  func.func private @func_external()
  func.func @func_with_file_locations(%arg0: i32) -> i32 {
    %0 = arith.addi %arg0, %arg0 : i32
    return %0 : i32
  }
}

// -----
module {
  func.func private @func_external()
  func.func @func_with_callsite_locations(%arg0: i32) -> i32 {
    %0 = arith.addi %arg0, %arg0 : i32
    return %0 : i32
  }
}

// -----
module {
  func.func private @func_external()
  func.func @no_inline_external() {
    call @func_external() : () -> ()
    return
  }
}

// -----
module {
  func.func private @func_external()
  func.func @multilevel_func_a() {
    return
  }
}

// -----
module {
  func.func private @func_external()
  func.func @convert_callee_fn(%arg0: i32) -> i32 {
    return %arg0 : i32
  }
}

// -----
module {
  func.func private @func_external()
  func.func @convert_callee_fn_multi_arg(%arg0: i32, %arg1: i32) {
    return
  }
}

// -----
module {
  func.func private @func_external()
  func.func @convert_callee_fn_multi_res() -> (i32, i32) {
    %c0_i32 = arith.constant 0 : i32
    return %c0_i32, %c0_i32 : i32, i32
  }
}

// -----
module {
  func.func private @func_external()
  func.func @inline_convert_call() -> i16 {
    %c0_i16 = arith.constant 0 : i16
    %0 = "test.conversion_call_op"(%c0_i16) {callee = @convert_callee_fn} : (i16) -> i16
    return %0 : i16
  }
}

// -----
module {
  func.func private @func_external()
  func.func @convert_callee_fn_multiblock() -> i32 {
    cf.br ^bb1
  ^bb1:  // pred: ^bb0
    %c0_i32 = arith.constant 0 : i32
    return %c0_i32 : i32
  }
}

// -----
module {
  func.func private @func_external()
  func.func @inline_convert_result_multiblock() -> i16 {
    %0 = "test.conversion_call_op"() {callee = @convert_callee_fn_multiblock} : () -> i16
    return %0 : i16
  }
}

// -----
module {
  func.func private @func_external()
  func.func @no_inline_convert_call() {
    %c0_i16 = arith.constant 0 : i16
    %c0_i64 = arith.constant 0 : i64
    "test.conversion_call_op"(%c0_i16, %c0_i64) {callee = @convert_callee_fn_multi_arg} : (i16, i64) -> ()
    %0:2 = "test.conversion_call_op"() {callee = @convert_callee_fn_multi_res} : () -> (i16, i64)
    return
  }
}

// -----
module {
  func.func private @func_external()
  func.func @simplify_return_constant() -> i32 {
    %c0_i32 = arith.constant 0 : i32
    return %c0_i32 : i32
  }
}

// -----
module {
  func.func private @func_external()
  func.func @no_inline_invalid_call() -> i32 {
    %0 = "test.conversion_call_op"() {callee = @convert_callee_fn_multiblock, noinline} : () -> i32
    return %0 : i32
  }
}

// -----
module {
  func.func private @func_external()
  func.func @func_with_block_args_location(%arg0: i32) {
    cf.br ^bb1(%arg0 : i32)
  ^bb1(%0: i32):  // pred: ^bb0
    "test.foo"(%0) : (i32) -> ()
    return
  }
}

// -----
module {
  func.func private @func_external()
  func.func @func_with_multiple_blocks(%arg0: i32) {
    cf.br ^bb1(%arg0 : i32)
  ^bb1(%0: i32):  // pred: ^bb0
    "test.foo"(%0) : (i32) -> ()
    return
  }
}

// -----
module {
  func.func private @func_external()
  func.func @inline_handle_attr_call(%arg0: i16, %arg1: i16) -> (i16, i16) {
    %0:2 = "test.conversion_call_op"(%arg0, %arg1) {callee = @handle_attr_callee_fn_multi_arg} : (i16, i16) -> (i16, i16)
    return %0#0, %0#1 : i16, i16
  }
}

// -----
module {
  func.func private @func_external()
  func.func @inline_convert_and_handle_attr_call(%arg0: i16) -> i16 {
    %0 = "test.conversion_call_op"(%arg0) {callee = @handle_attr_callee_fn} : (i16) -> i16
    return %0 : i16
  }
}

// -----
module {
  func.func @inline_functional_region_multiblock(%arg0: i32) -> i32 {
    %0 = "test.functional_region_op"() ({
    ^bb0(%arg1: i32):
      %2 = arith.addi %arg1, %arg1 : i32
      cf.br ^bb1(%2 : i32)
    ^bb1(%3: i32):  // pred: ^bb0
      %4 = arith.addi %3, %3 : i32
      "test.return"(%4) : (i32) -> ()
    }) : () -> ((i32) -> i32)
    %1 = call_indirect %0(%arg0) : (i32) -> i32
    return %1 : i32
  }
}

