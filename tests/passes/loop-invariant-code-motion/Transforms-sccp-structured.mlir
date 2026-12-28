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
  func.func @loop_inner_control_flow(%arg0: index, %arg1: index, %arg2: index) -> i32 {
    %c1_i32 = arith.constant 1 : i32
    %c20_i32 = arith.constant 20 : i32
    %0 = scf.for %arg3 = %arg0 to %arg1 step %arg2 iter_args(%arg4 = %c1_i32) -> (i32) {
      %1 = arith.cmpi ult, %arg4, %c20_i32 : i32
      %2 = scf.if %1 -> (i32) {
        %c1_i32_0 = arith.constant 1 : i32
        scf.yield %c1_i32_0 : i32
      } else {
        %3 = arith.addi %arg4, %c1_i32 : i32
        scf.yield %3 : i32
      }
      scf.yield %2 : i32
    }
    return %0 : i32
  }
}

// -----
// the same
// -----
// the same
// -----
// the same
