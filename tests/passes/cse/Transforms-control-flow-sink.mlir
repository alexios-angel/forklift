module {
  func.func @test_multiblock_region_sink(%arg0: i32, %arg1: i32, %arg2: i32) -> i32 {
    %0 = arith.addi %arg1, %arg2 : i32
    %1 = arith.addi %0, %arg2 : i32
    %2 = arith.addi %1, %arg1 : i32
    %3 = "test.any_cond"() ({
      cf.br ^bb1(%2 : i32)
    ^bb1(%5: i32):  // pred: ^bb0
      %6 = arith.addi %5, %2 : i32
      "test.yield"(%6) : (i32) -> ()
    }) : () -> i32
    %4 = arith.addi %0, %3 : i32
    return %4 : i32
  }
}

// -----
module {
  func.func @test_not_sunk_deeply(%arg0: i32) -> i32 {
    %0 = arith.addi %arg0, %arg0 : i32
    %1 = "test.any_cond"() ({
      cf.br ^bb1
    ^bb1:  // pred: ^bb0
      "test.yield"(%0) : (i32) -> ()
    }) : () -> i32
    return %1 : i32
  }
}

