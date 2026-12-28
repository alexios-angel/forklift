// the same
// -----
// the same
// -----
// the same
// -----
module {
  func.func private @ext_cond_fn() -> i1
  func.func private @ext_cond_and_value_fn() -> (i1, i32)
  func.func @simple_control_flow_constant_overdefined(%arg0: i32, %arg1: i1) -> i32 {
    %c2_i32 = arith.constant 2 : i32
    cf.cond_br %arg1, ^bb1, ^bb2(%arg0 : i32)
  ^bb1:  // pred: ^bb0
    cf.br ^bb2(%c2_i32 : i32)
  ^bb2(%0: i32):  // 2 preds: ^bb0, ^bb1
    return %0 : i32
  }
}

// -----
// the same
// -----
// the same
// -----
module {
  func.func private @ext_cond_fn() -> i1
  func.func private @ext_cond_and_value_fn() -> (i1, i32)
  func.func @simple_loop_inner_control_flow(%arg0: i32) -> i32 {
    %c1_i32 = arith.constant 1 : i32
    cf.br ^bb1(%c1_i32 : i32)
  ^bb1(%0: i32):  // 3 preds: ^bb0, ^bb3, ^bb4
    %1 = call @ext_cond_fn() : () -> i1
    cf.cond_br %1, ^bb5(%0 : i32), ^bb2
  ^bb2:  // pred: ^bb1
    %c20_i32 = arith.constant 20 : i32
    %2 = arith.cmpi ult, %0, %c20_i32 : i32
    cf.cond_br %2, ^bb3, ^bb4
  ^bb3:  // pred: ^bb2
    cf.br ^bb1(%c1_i32 : i32)
  ^bb4:  // pred: ^bb2
    %3 = arith.addi %0, %c1_i32 : i32
    cf.br ^bb1(%3 : i32)
  ^bb5(%4: i32):  // pred: ^bb1
    return %4 : i32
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
