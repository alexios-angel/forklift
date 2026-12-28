// the same
// -----
// the same
// -----
module {
  func.func @scf_loop_unroll_factor_1_promote() {
    %c1 = arith.constant 1 : index
    %c0 = arith.constant 0 : index
    scf.for %arg0 = %c0 to %c1 step %c1 {
      %0 = "test.foo"(%arg0) : (index) -> i32
    }
    return
  }
}

// -----
// the same
