// the same
// -----
module {
  func.func @exec_region_multiple_yields(%arg0: i32, %arg1: index, %arg2: i32) -> i32 {
    %c0 = arith.constant 0 : index
    %c1 = arith.constant 1 : index
    %0 = scf.for %arg3 = %c0 to %arg1 step %c1 iter_args(%arg4 = %arg0) -> (i32) {
      %1 = scf.execute_region -> i32 {
        %2 = arith.cmpi slt, %arg3, %c1 : index
        cf.cond_br %2, ^bb1, ^bb2
      ^bb1:  // pred: ^bb0
        %3 = arith.subi %arg4, %arg0 : i32
        scf.yield %3 : i32
      ^bb2:  // pred: ^bb0
        %4 = arith.muli %arg4, %arg2 : i32
        scf.yield %4 : i32
      }
      scf.yield %1 : i32
    }
    return %0 : i32
  }
}

