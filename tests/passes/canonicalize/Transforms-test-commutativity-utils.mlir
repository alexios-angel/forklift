// the same
// -----
module {
  func.func @test_small_pattern_2(%arg0: i32) -> i32 {
    %c0_i32 = arith.constant 0 : i32
    %0 = "test.constant"() {value = 0 : i32} : () -> i32
    %1 = arith.addi %arg0, %arg0 : i32
    %2 = "test.op_commutative"(%0, %c0_i32, %1, %arg0) : (i32, i32, i32, i32) -> i32
    return %2 : i32
  }
}

// -----
// the same
