module {
  func.func @merge_constants() -> (index, index, index, index) {
    %c42 = arith.constant 42 : index
    return %c42, %c42, %c42, %c42 : index, index, index, index
  }
}

