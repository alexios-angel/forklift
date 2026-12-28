module {
  func.func private @ext_cond_fn() -> i1
  func.func private @ext_cond_and_value_fn() -> (i1, i32)
  func.func @no_control_flow(%arg0: i32) -> i32 {
    %c1_i32 = arith.constant 1 : i32
    return %c1_i32 : i32
  }
}

// -----
module {
  func.func private @ext_cond_fn() -> i1
  func.func private @ext_cond_and_value_fn() -> (i1, i32)
  func.func @simple_control_flow(%arg0: i32) -> i32 {
    %c1_i32 = arith.constant 1 : i32
    return %c1_i32 : i32
  }
}

// -----
module {
  func.func private @ext_cond_fn() -> i1
  func.func private @ext_cond_and_value_fn() -> (i1, i32)
  func.func @simple_control_flow_overdefined(%arg0: i32, %arg1: i1) -> i32 {
    %c1_i32 = arith.constant 1 : i32
    %0 = arith.select %arg1, %c1_i32, %arg0 : i32
    return %0 : i32
  }
}

// -----
module {
  func.func private @ext_cond_fn() -> i1
  func.func private @ext_cond_and_value_fn() -> (i1, i32)
  func.func @simple_control_flow_constant_overdefined(%arg0: i32, %arg1: i1) -> i32 {
    %c2_i32 = arith.constant 2 : i32
    %0 = arith.select %arg1, %c2_i32, %arg0 : i32
    return %0 : i32
  }
}

// -----
module {
  func.func private @ext_cond_fn() -> i1
  func.func private @ext_cond_and_value_fn() -> (i1, i32)
  func.func @unknown_terminator(%arg0: i32, %arg1: i1) -> i32 {
    %c1_i32 = arith.constant 1 : i32
    "foo.cond_br"()[^bb1, ^bb2] : () -> ()
  ^bb1:  // pred: ^bb0
    cf.br ^bb2(%c1_i32 : i32)
  ^bb2(%0: i32):  // 2 preds: ^bb0, ^bb1
    return %0 : i32
  }
}

// -----
module {
  func.func private @ext_cond_fn() -> i1
  func.func private @ext_cond_and_value_fn() -> (i1, i32)
  func.func @simple_loop(%arg0: i32, %arg1: i1) -> i32 {
    %c1_i32 = arith.constant 1 : i32
    cf.cond_br %arg1, ^bb1(%c1_i32 : i32), ^bb2(%c1_i32 : i32)
  ^bb1(%0: i32):  // 2 preds: ^bb0, ^bb1
    %1 = call @ext_cond_fn() : () -> i1
    cf.cond_br %1, ^bb1(%0 : i32), ^bb2(%0 : i32)
  ^bb2(%2: i32):  // 2 preds: ^bb0, ^bb1
    return %2 : i32
  }
}

// -----
module {
  func.func private @ext_cond_fn() -> i1
  func.func private @ext_cond_and_value_fn() -> (i1, i32)
  func.func @simple_loop_inner_control_flow(%arg0: i32) -> i32 {
    %c20_i32 = arith.constant 20 : i32
    %c1_i32 = arith.constant 1 : i32
    cf.br ^bb1(%c1_i32 : i32)
  ^bb1(%0: i32):  // 3 preds: ^bb0, ^bb2, ^bb3
    %1 = call @ext_cond_fn() : () -> i1
    cf.cond_br %1, ^bb4(%0 : i32), ^bb2
  ^bb2:  // pred: ^bb1
    %2 = arith.cmpi ult, %0, %c20_i32 : i32
    cf.cond_br %2, ^bb1(%c1_i32 : i32), ^bb3
  ^bb3:  // pred: ^bb2
    %3 = arith.addi %0, %c1_i32 : i32
    cf.br ^bb1(%3 : i32)
  ^bb4(%4: i32):  // pred: ^bb1
    return %4 : i32
  }
}

// -----
module {
  func.func private @ext_cond_fn() -> i1
  func.func private @ext_cond_and_value_fn() -> (i1, i32)
  func.func @simple_loop_overdefined(%arg0: i32, %arg1: i1) -> i32 {
    %c1_i32 = arith.constant 1 : i32
    cf.cond_br %arg1, ^bb1, ^bb2(%c1_i32 : i32)
  ^bb1:  // 2 preds: ^bb0, ^bb1
    %0:2 = call @ext_cond_and_value_fn() : () -> (i1, i32)
    cf.cond_br %0#0, ^bb1, ^bb2(%0#1 : i32)
  ^bb2(%1: i32):  // 2 preds: ^bb0, ^bb1
    return %1 : i32
  }
}

// -----
module {
  func.func private @ext_cond_fn() -> i1
  func.func private @ext_cond_and_value_fn() -> (i1, i32)
  func.func @recheck_executable_edge(%arg0: i1) -> (i1, i1) {
    return %arg0, %arg0 : i1, i1
  }
}

// -----
module {
  func.func private @ext_cond_fn() -> i1
  func.func private @ext_cond_and_value_fn() -> (i1, i32)
  func.func @simple_produced_operand() -> (i32, i32) {
    %c1_i32 = arith.constant 1 : i32
    "test.internal_br"(%c1_i32)[^bb1, ^bb2] {operandSegmentSizes = array<i32: 0, 1>} : (i32) -> ()
  ^bb1:  // pred: ^bb0
    cf.br ^bb2(%c1_i32, %c1_i32 : i32, i32)
  ^bb2(%0: i32, %1: i32):  // 2 preds: ^bb0, ^bb1
    return %0, %1 : i32, i32
  }
}

// -----
module {
  func.func private @ext_cond_fn() -> i1
  func.func private @ext_cond_and_value_fn() -> (i1, i32)
  func.func @inplace_fold() -> i32 {
    %c10_i32 = arith.constant 10 : i32
    %c5_i32 = arith.constant 5 : i32
    %0 = "test.op_in_place_fold_success"() : () -> i1
    cf.cond_br %0, ^bb1, ^bb2
  ^bb1:  // pred: ^bb0
    return %c10_i32 : i32
  ^bb2:  // pred: ^bb0
    return %c5_i32 : i32
  }
}

// -----
module {
  func.func private @ext_cond_fn() -> i1
  func.func private @ext_cond_and_value_fn() -> (i1, i32)
  func.func @op_with_region() -> i32 {
    %c10_i32 = arith.constant 10 : i32
    %c5_i32 = arith.constant 5 : i32
    %0 = "test.op_with_region"() ({
    }) : () -> i1
    cf.cond_br %0, ^bb1, ^bb2
  ^bb1:  // pred: ^bb0
    return %c10_i32 : i32
  ^bb2:  // pred: ^bb0
    return %c5_i32 : i32
  }
}

// -----
module {
  func.func @fold_to_non_operand_value(%arg0: i64, %arg1: i1) -> i64 {
    %c1_i64 = arith.constant 1 : i64
    cf.cond_br %arg1, ^bb2(%c1_i64 : i64), ^bb1
  ^bb1:  // pred: ^bb0
    %0 = arith.addi %arg0, %c1_i64 : i64
    cf.br ^bb2(%0 : i64)
  ^bb2(%1: i64):  // 2 preds: ^bb0, ^bb1
    return %1 : i64
  }
}

