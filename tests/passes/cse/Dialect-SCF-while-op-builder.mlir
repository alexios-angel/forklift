module {
  func.func @testMatchingTypes(%arg0: i32) {
    return
  }
}

// -----
module {
  func.func @testNonMatchingTypes(%arg0: i32) {
    %c1_i32 = arith.constant 1 : i32
    %c10_i32 = arith.constant 10 : i32
    return
  }
}

