// the same
// -----
// the same
// -----
module {
  func.func @loop_unroll_static_yield_value_defined_above(%arg0: i32) {
    return
  }
}

// -----
// the same
// -----
// the same
// -----
module {
  func.func @unroll_unsigned_i1_tc1() -> (i32, i32) {
    %c14_i32 = arith.constant 14 : i32
    %c49_i32 = arith.constant 49 : i32
    return %c14_i32, %c49_i32 : i32, i32
  }
}

// -----
// the same
// -----
module {
  func.func @unroll_unsigned_i2_step2_bug2() -> (i32, i32) {
    %c14_i32 = arith.constant 14 : i32
    %c49_i32 = arith.constant 49 : i32
    return %c14_i32, %c49_i32 : i32, i32
  }
}

