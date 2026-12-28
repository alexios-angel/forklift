// the same
// -----
// the same
// -----
module {
  func.func @loop_unroll_static_yield_value_defined_above(%arg0: i32) {
    %c42_i32 = arith.constant 42 : i32
    %c0 = arith.constant 0 : index
    %c1 = arith.constant 1 : index
    %c4 = arith.constant 4 : index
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
    %c7_i32 = arith.constant 7 : i32
    %false = arith.constant false
    %true = arith.constant true
    %0:2 = scf.for unsigned %arg0 = %false to %true step %true iter_args(%arg1 = %c7_i32, %arg2 = %c7_i32) -> (i32, i32)  : i1 {
      %1 = arith.addi %arg1, %arg2 : i32
      %2 = arith.muli %arg1, %arg2 : i32
      scf.yield %1, %2 : i32, i32
    }
    return %0#0, %0#1 : i32, i32
  }
}

// -----
// the same
// -----
module {
  func.func @unroll_unsigned_i2_step2_bug2() -> (i32, i32) {
    %c7_i32 = arith.constant 7 : i32
    %c0_i2 = arith.constant 0 : i2
    %c-2_i2 = arith.constant -2 : i2
    %0:2 = scf.for unsigned %arg0 = %c0_i2 to %c-2_i2 step %c-2_i2 iter_args(%arg1 = %c7_i32, %arg2 = %c7_i32) -> (i32, i32)  : i2 {
      %1 = arith.addi %arg1, %arg2 : i32
      %2 = arith.muli %arg1, %arg2 : i32
      scf.yield %1, %2 : i32, i32
    }
    return %0#0, %0#1 : i32, i32
  }
}

