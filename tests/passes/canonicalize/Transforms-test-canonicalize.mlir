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
  func.func @test_commutative_multi_cst(%arg0: i32, %arg1: i32) -> (i32, i32) {
    %c42_i32 = arith.constant 42 : i32
    %0 = "test.op_commutative"(%c42_i32, %arg0, %arg1, %c42_i32) : (i32, i32, i32, i32) -> i32
    %1 = "test.op_commutative"(%arg0, %c42_i32, %c42_i32, %arg1) : (i32, i32, i32, i32) -> i32
    return %0, %1 : i32, i32
  }
}

// -----
// the same
// -----
module {
  func.func @test_region_simplify(%arg0: i32, %arg1: i1) -> i32 {
    "test.br"(%arg0, %arg0)[^bb1] : (i32, i32) -> ()
  ^bb1(%0: i32):  // pred: ^bb0
    return %0 : i32
  }
}

