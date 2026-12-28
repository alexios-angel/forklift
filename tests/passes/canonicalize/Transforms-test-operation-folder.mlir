// the same
// -----
// the same
// -----
// the same
// -----
module {
  func.func @test_fold_nofold_nocse() -> (i32, i32, i32, i32, i32, i32) {
    %c0_i32 = arith.constant 0 : i32
    %c1_i32 = arith.constant 1 : i32
    %c2_i32 = arith.constant 2 : i32
    %c3_i32 = arith.constant 3 : i32
    return %c1_i32, %c2_i32, %c3_i32, %c0_i32, %c1_i32, %c2_i32 : i32, i32, i32, i32, i32, i32
  }
}

