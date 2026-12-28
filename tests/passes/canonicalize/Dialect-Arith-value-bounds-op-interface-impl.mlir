module {
  func.func @arith_addi(%arg0: index) -> index {
    %c5 = arith.constant 5 : index
    %0 = arith.addi %arg0, %c5 : index
    %1 = "test.reify_bound"(%0) : (index) -> index
    return %1 : index
  }
}

// -----
module {
  func.func @arith_subi(%arg0: index) -> index {
    %c5 = arith.constant 5 : index
    %0 = arith.subi %c5, %arg0 : index
    %1 = "test.reify_bound"(%0) : (index) -> index
    return %1 : index
  }
}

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
module {
  func.func @arith_muli_integer(%arg0: i32) -> index {
    %c7_i32 = arith.constant 7 : i32
    %0 = arith.muli %arg0, %c7_i32 : i32
    %1 = "test.reify_bound"(%0) {allow_integer_type} : (i32) -> index
    return %1 : index
  }
}

// -----
module {
  func.func @arith_muli_non_pure(%arg0: index, %arg1: index) -> index {
    %0 = arith.muli %arg0, %arg1 : index
    %1 = "test.reify_bound"(%0) : (index) -> index
    return %1 : index
  }
}

// -----
module {
  func.func @arith_floordivsi(%arg0: index) -> index {
    %c5 = arith.constant 5 : index
    %0 = arith.floordivsi %arg0, %c5 : index
    %1 = "test.reify_bound"(%0) : (index) -> index
    return %1 : index
  }
}

// -----
module {
  func.func @arith_floordivsi_non_pure(%arg0: index, %arg1: index) -> index {
    %0 = arith.floordivsi %arg0, %arg1 : index
    %1 = "test.reify_bound"(%0) : (index) -> index
    return %1 : index
  }
}

// -----
module {
  func.func @arith_ceildivsi(%arg0: index) -> index {
    %c5 = arith.constant 5 : index
    %0 = arith.ceildivsi %arg0, %c5 : index
    %1 = "test.reify_bound"(%0) : (index) -> index
    return %1 : index
  }
}

// -----
module {
  func.func @arith_ceildivsi_non_pure(%arg0: index, %arg1: index) -> index {
    %0 = arith.ceildivsi %arg0, %arg1 : index
    %1 = "test.reify_bound"(%0) : (index) -> index
    return %1 : index
  }
}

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
#map = affine_map<()[s0] -> (s0 floordiv 5)>
#map1 = affine_map<()[s0] -> (s0 ceildiv 5)>
module {
  func.func @arith_divsi_unknown_lhs_constant_rhs(%arg0: index) {
    %c5 = arith.constant 5 : index
    %0 = arith.divsi %arg0, %c5 : index
    "test.compare"(%0, %arg0) {cmp = "GE", rhs_map = #map} : (index, index) -> ()
    "test.compare"(%0, %arg0) {cmp = "LE", rhs_map = #map1} : (index, index) -> ()
    return
  }
}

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
module {
  func.func @arith_remsi_positive_lhs_symbolic_positive_rhs(%arg0: index) -> index {
    %c1 = arith.constant 1 : index
    %c7 = arith.constant 7 : index
    %0 = arith.maxsi %arg0, %c1 : index
    %1 = arith.remsi %c7, %0 : index
    %2 = "test.reify_bound"(%1) {constant, type = "LB"} : (index) -> index
    return %2 : index
  }
}

// -----
module {
  func.func @arith_remsi_negative_lhs_symbolic_positive_rhs(%arg0: index) -> index {
    %c1 = arith.constant 1 : index
    %c-7 = arith.constant -7 : index
    %0 = arith.maxsi %arg0, %c1 : index
    %1 = arith.remsi %c-7, %0 : index
    %2 = "test.reify_bound"(%1) {constant, type = "UB"} : (index) -> index
    return %2 : index
  }
}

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
module {
  func.func @arith_remui_symbolic_dividend(%arg0: index) -> index {
    %c5 = arith.constant 5 : index
    %0 = arith.remui %arg0, %c5 : index
    %1 = "test.reify_bound"(%0) {constant, type = "UB"} : (index) -> index
    return %1 : index
  }
}

// -----
module {
  func.func @arith_remui_unknown_divisor(%arg0: index, %arg1: index) -> index {
    %0 = arith.remui %arg0, %arg1 : index
    %1 = "test.reify_bound"(%0) {constant, type = "UB"} : (index) -> index
    return %1 : index
  }
}

// -----
module {
  func.func @arith_const() -> index {
    %c5 = arith.constant 5 : index
    %0 = "test.reify_bound"(%c5) : (index) -> index
    return %0 : index
  }
}

// -----
module {
  func.func @arith_addi_integer_constant() -> index {
    %c12_i32 = arith.constant 12 : i32
    %0 = "test.reify_bound"(%c12_i32) {allow_integer_type, constant} : (i32) -> index
    return %0 : index
  }
}

// -----
module {
  func.func @arith_select(%arg0: i1) -> (index, index) {
    %c5 = arith.constant 5 : index
    %c9 = arith.constant 9 : index
    %0 = arith.select %arg0, %c5, %c9 : index
    %1 = "test.reify_bound"(%0) {type = "LB"} : (index) -> index
    %2 = "test.reify_bound"(%0) {type = "UB"} : (index) -> index
    return %1, %2 : index, index
  }
}

// -----
module {
  func.func @arith_select_elementwise(%arg0: tensor<?xf32>, %arg1: tensor<?xf32>, %arg2: tensor<?xi1>) -> index {
    %0 = arith.select %arg2, %arg0, %arg1 : tensor<?xi1>, tensor<?xf32>
    %1 = "test.reify_bound"(%0) {dim = 0 : i64, type = "EQ"} : (tensor<?xf32>) -> index
    return %1 : index
  }
}

// -----
module {
  func.func @arith_minsi(%arg0: index) -> index {
    %c4 = arith.constant 4 : index
    %0 = arith.minsi %arg0, %c4 : index
    %1 = "test.reify_bound"(%0) {type = "UB"} : (index) -> index
    return %1 : index
  }
}

// -----
module {
  func.func @arith_minsi_lb(%arg0: index) -> index {
    %c4 = arith.constant 4 : index
    %0 = arith.minsi %arg0, %c4 : index
    %1 = "test.reify_bound"(%0) {type = "LB"} : (index) -> index
    return %1 : index
  }
}

// -----
module {
  func.func @arith_maxsi(%arg0: index) -> index {
    %c4 = arith.constant 4 : index
    %0 = arith.maxsi %arg0, %c4 : index
    %1 = "test.reify_bound"(%0) {type = "LB"} : (index) -> index
    return %1 : index
  }
}

// -----
module {
  func.func @arith_maxsi_ub(%arg0: index) -> index {
    %c4 = arith.constant 4 : index
    %0 = arith.maxsi %arg0, %c4 : index
    %1 = "test.reify_bound"(%0) {type = "UB"} : (index) -> index
    return %1 : index
  }
}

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
module {
  func.func @arith_maxui_unknown_operand(%arg0: index) -> index {
    %c4 = arith.constant 4 : index
    %0 = arith.maxui %arg0, %c4 : index
    %1 = "test.reify_bound"(%0) {constant, type = "LB"} : (index) -> index
    return %1 : index
  }
}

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
module {
  func.func @arith_minui_nonneg_symbolic(%arg0: index) -> index {
    %c0 = arith.constant 0 : index
    %c4 = arith.constant 4 : index
    %0 = arith.maxsi %arg0, %c0 : index
    %1 = arith.minui %0, %c4 : index
    %2 = "test.reify_bound"(%1) {constant, type = "UB"} : (index) -> index
    return %2 : index
  }
}

// -----
module {
  func.func @arith_minui_negative_symbolic(%arg0: index) -> index {
    %c-1 = arith.constant -1 : index
    %c4 = arith.constant 4 : index
    %0 = arith.minsi %arg0, %c-1 : index
    %1 = arith.minui %0, %c4 : index
    %2 = "test.reify_bound"(%1) {constant, type = "UB"} : (index) -> index
    return %2 : index
  }
}

// -----
module {
  func.func @arith_maxui_nonneg_symbolic(%arg0: index) -> index {
    %c0 = arith.constant 0 : index
    %c4 = arith.constant 4 : index
    %0 = arith.maxsi %arg0, %c0 : index
    %1 = arith.maxui %0, %c4 : index
    %2 = "test.reify_bound"(%1) {constant, type = "LB"} : (index) -> index
    return %2 : index
  }
}

// -----
module {
  func.func @arith_maxui_negative_symbolic(%arg0: index) -> index {
    %c-1 = arith.constant -1 : index
    %c4 = arith.constant 4 : index
    %0 = arith.minsi %arg0, %c-1 : index
    %1 = arith.maxui %0, %c4 : index
    %2 = "test.reify_bound"(%1) {constant, type = "LB"} : (index) -> index
    return %2 : index
  }
}

