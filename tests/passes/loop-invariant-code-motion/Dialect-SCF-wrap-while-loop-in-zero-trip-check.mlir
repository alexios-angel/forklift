module {
  func.func @wrap_while_loop_in_zero_trip_check(%arg0: i32) -> i32 {
    %c0_i32 = arith.constant 0 : i32
    %c5_i32 = arith.constant 5 : i32
    %0 = arith.addi %arg0, %c5_i32 : i32
    %1:2 = scf.while (%arg1 = %c0_i32) : (i32) -> (i32, i32) {
      %2 = arith.cmpi slt, %arg1, %arg0 : i32
      scf.condition(%2) %arg1, %0 : i32, i32
    } do {
    ^bb0(%arg1: i32, %arg2: i32):
      %2 = arith.addi %arg1, %arg2 : i32
      scf.yield %2 : i32
    }
    return %1#0 : i32
  }
}

// -----
// the same
// -----
// the same
