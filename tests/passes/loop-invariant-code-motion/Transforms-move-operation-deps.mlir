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
  func.func @move_op_using_outer_loop_iv(%arg0: index, %arg1: index, %arg2: index) -> index {
    %0 = scf.for %arg3 = %arg0 to %arg1 step %arg2 iter_args(%arg4 = %arg0) -> (index) {
      %1 = "before"() : () -> index
      %2 = arith.addi %arg3, %arg3 {to_move} : index
      scf.for %arg5 = %arg0 to %arg1 step %arg2 {
        "use"(%2) : (index) -> ()
      }
      scf.yield %arg4 : index
    }
    return %0 : index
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
