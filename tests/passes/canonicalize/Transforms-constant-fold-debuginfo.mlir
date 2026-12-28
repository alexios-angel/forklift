module {
  func.func @fold_and_merge() -> (i32, i32) {
    %c6_i32 = arith.constant 6 : i32
    return %c6_i32, %c6_i32 : i32, i32
  }
}

