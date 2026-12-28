module {
  func.func @static_loop_with_step() {
    %c0 = arith.constant 0 : index
    %c3 = arith.constant 3 : index
    %c22 = arith.constant 22 : index
    %c24 = arith.constant 24 : index
    return
  }
}

// -----
module {
  func.func @tile_nested_innermost() {
    %c2 = arith.constant 2 : index
    %c0 = arith.constant 0 : index
    %c1 = arith.constant 1 : index
    return
  }
}

// -----
module {
  func.func @tile_nested_in_non_ploop() {
    %c0 = arith.constant 0 : index
    %c1 = arith.constant 1 : index
    %c2 = arith.constant 2 : index
    return
  }
}

