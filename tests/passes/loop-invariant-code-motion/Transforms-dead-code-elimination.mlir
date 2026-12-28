// the same
// -----
module {
  func.func @eliminate_from_region(%arg0: index, %arg1: index, %arg2: index) {
    %c5_i16 = arith.constant 5 : i16
    %c10_i16 = arith.constant 10 : i16
    scf.for %arg3 = %arg0 to %arg1 step %arg2 {
      "test.print"(%c5_i16) : (i16) -> ()
    }
    return
  }
}

// -----
module {
  func.func @eliminate_op_with_region(%arg0: index, %arg1: index, %arg2: index) {
    %c0_i16 = arith.constant 0 : i16
    %c5_i16 = arith.constant 5 : i16
    %0 = scf.for %arg3 = %arg0 to %arg1 step %arg2 iter_args(%arg4 = %c0_i16) -> (i16) {
      %1 = arith.addi %arg4, %c5_i16 : i16
      scf.yield %1 : i16
    }
    return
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
