module {
  func.func @test_small_pattern_1(%arg0: i32) -> i32 {
    %c45_i32 = arith.constant 45 : i32
    %0 = "test.addi"(%arg0, %arg0) : (i32, i32) -> i32
    %1 = arith.addi %arg0, %arg0 : i32
    %2 = arith.muli %arg0, %arg0 : i32
    %3 = "test.op_commutative"(%c45_i32, %0, %1, %2) : (i32, i32, i32, i32) -> i32
    return %3 : i32
  }
}

// -----
module {
  func.func @test_small_pattern_2(%arg0: i32) -> i32 {
    %0 = "test.constant"() {value = 0 : i32} : () -> i32
    %c0_i32 = arith.constant 0 : i32
    %1 = arith.addi %arg0, %arg0 : i32
    %2 = "test.op_commutative"(%0, %c0_i32, %1, %arg0) : (i32, i32, i32, i32) -> i32
    return %2 : i32
  }
}

// -----
module {
  func.func @test_large_pattern(%arg0: i32, %arg1: i32) -> i32 {
    %0 = arith.divsi %arg0, %arg1 : i32
    %1 = arith.divsi %0, %arg0 : i32
    %2 = arith.divsi %1, %arg1 : i32
    %3 = arith.addi %1, %arg1 : i32
    %4 = arith.subi %2, %3 : i32
    %5 = "test.addi"(%arg0, %arg0) : (i32, i32) -> i32
    %6 = arith.divsi %4, %5 : i32
    %7 = arith.muli %1, %arg1 : i32
    %8 = arith.subi %2, %7 : i32
    %9 = "test.addi"(%arg0, %arg0) : (i32, i32) -> i32
    %10 = arith.divsi %8, %9 : i32
    %11 = arith.divsi %6, %arg1 : i32
    %12 = arith.subi %arg1, %arg0 : i32
    %13 = "test.op_commutative"(%11, %8, %11, %7) : (i32, i32, i32, i32) -> i32
    %14 = arith.divsi %12, %13 : i32
    %15 = arith.addi %2, %14 : i32
    %16 = arith.subi %15, %arg1 : i32
    %17 = "test.addi"(%arg0, %arg0) : (i32, i32) -> i32
    %18 = arith.divsi %16, %17 : i32
    %19 = "test.addi"(%arg0, %15) : (i32, i32) -> i32
    %20 = arith.divsi %16, %19 : i32
    %21 = "test.op_large_commutative"(%15, %6, %10, %14, %18, %20, %18) : (i32, i32, i32, i32, i32, i32, i32) -> i32
    return %21 : i32
  }
}

