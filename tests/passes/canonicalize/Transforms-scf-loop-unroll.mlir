// the same
// -----
// the same
// -----
module {
  func.func @scf_loop_unroll_factor_1_promote() {
    %c0 = arith.constant 0 : index
    %0 = "test.foo"(%c0) : (index) -> i32
    return
  }
}

// -----
// the same
