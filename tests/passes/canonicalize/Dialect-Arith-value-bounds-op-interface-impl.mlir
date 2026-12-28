module {
  func.func @arith_addi(%arg0: index) -> index {
    %c5 = arith.constant 5 : index
    %0 = arith.addi %arg0, %c5 : index
    %1 = "test.reify_bound"(%0) : (index) -> index
    return %1 : index
  }
}

// -----
// the same
// -----
module {
  func.func @arith_muli(%arg0: index) -> index {
    %c5 = arith.constant 5 : index
    %0 = arith.muli %arg0, %c5 : index
    %1 = "test.reify_bound"(%0) : (index) -> index
    return %1 : index
  }
}

// -----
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
// the same
// -----
module {
  func.func @arith_divui_constant() -> index {
    %c1 = arith.constant 1 : index
    %0 = "test.reify_bound"(%c1) : (index) -> index
    return %0 : index
  }
}

// -----
module {
  func.func @arith_divui_positive_lhs() -> index {
    %c1 = arith.constant 1 : index
    %0 = "test.reify_bound"(%c1) {constant, type = "LB"} : (index) -> index
    return %0 : index
  }
}

// -----
module {
  func.func @arith_divsi_negative_positive() -> index {
    %c-1 = arith.constant -1 : index
    %0 = "test.reify_bound"(%c-1) : (index) -> index
    return %0 : index
  }
}

// -----
module {
  func.func @arith_divsi_negative_lhs() -> index {
    %c-3 = arith.constant -3 : index
    %0 = "test.reify_bound"(%c-3) {constant, type = "UB"} : (index) -> index
    return %0 : index
  }
}

// -----
// the same
// -----
module {
  func.func @arith_remsi_positive_positive() -> (index, index) {
    %c2 = arith.constant 2 : index
    %0 = "test.reify_bound"(%c2) {type = "LB"} : (index) -> index
    %1 = "test.reify_bound"(%c2) {type = "UB"} : (index) -> index
    return %0, %1 : index, index
  }
}

// -----
module {
  func.func @arith_remsi_negative_positive() -> (index, index) {
    %c-2 = arith.constant -2 : index
    %0 = "test.reify_bound"(%c-2) {type = "LB"} : (index) -> index
    %1 = "test.reify_bound"(%c-2) {type = "UB"} : (index) -> index
    return %0, %1 : index, index
  }
}

// -----
module {
  func.func @arith_remsi_positive_negative() -> (index, index) {
    %c2 = arith.constant 2 : index
    %0 = "test.reify_bound"(%c2) {type = "LB"} : (index) -> index
    %1 = "test.reify_bound"(%c2) {type = "UB"} : (index) -> index
    return %0, %1 : index, index
  }
}

// -----
module {
  func.func @arith_remsi_negative_negative() -> (index, index) {
    %c-2 = arith.constant -2 : index
    %0 = "test.reify_bound"(%c-2) {type = "LB"} : (index) -> index
    %1 = "test.reify_bound"(%c-2) {type = "UB"} : (index) -> index
    return %0, %1 : index, index
  }
}

// -----
// the same
// -----
// the same
// -----
module {
  func.func @arith_remui_constant() -> (index, index) {
    %c2 = arith.constant 2 : index
    %0 = "test.reify_bound"(%c2) {type = "LB"} : (index) -> index
    %1 = "test.reify_bound"(%c2) {type = "UB"} : (index) -> index
    return %0, %1 : index, index
  }
}

// -----
// the same
// -----
// the same
// -----
// the same
// -----
module {
  func.func @arith_addi_integer_constant() -> index {
    %c12_i32 = arith.constant 12 : i32
    %0 = "test.reify_bound"(%c12_i32) {allow_integer_type, constant} : (i32) -> index
    return %0 : index
  }
}

// -----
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
// the same
// -----
module {
  func.func @arith_extsi_const() -> index {
    %c-5_i64 = arith.constant -5 : i64
    %0 = "test.reify_bound"(%c-5_i64) {allow_integer_type, constant} : (i64) -> index
    return %0 : index
  }
}

// -----
module {
  func.func @arith_minui() -> index {
    %c4 = arith.constant 4 : index
    %0 = "test.reify_bound"(%c4) {type = "UB"} : (index) -> index
    return %0 : index
  }
}

// -----
module {
  func.func @arith_maxui() -> index {
    %c10 = arith.constant 10 : index
    %0 = "test.reify_bound"(%c10) {type = "LB"} : (index) -> index
    return %0 : index
  }
}

// -----
// the same
// -----
module {
  func.func @arith_minui_wraparound() -> index {
    %c10_i8 = arith.constant 10 : i8
    %0 = "test.reify_bound"(%c10_i8) {allow_integer_type, type = "UB"} : (i8) -> index
    return %0 : index
  }
}

// -----
module {
  func.func @arith_maxui_wraparound() -> index {
    %c-1_i8 = arith.constant -1 : i8
    %0 = "test.reify_bound"(%c-1_i8) {allow_integer_type, type = "LB"} : (i8) -> index
    return %0 : index
  }
}

// -----
module {
  func.func @arith_maxui_addi() -> index {
    %c14 = arith.constant 14 : index
    %0 = "test.reify_bound"(%c14) {constant, type = "LB"} : (index) -> index
    return %0 : index
  }
}

// -----
// the same
// -----
// the same
// -----
// the same
// -----
// the same
