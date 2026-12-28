module {
  func.func @hoist_scf_for_with_unknown_trip_count_unit_step(%arg0: index, %arg1: index) {
    %c1 = arith.constant 1 : index
    return
  }
}

// -----
module {
  func.func @hoist_scf_for_with_unknown_trip_count_non_unit_constant_step(%arg0: index, %arg1: index) {
    %c1 = arith.constant 1 : index
    %c2 = arith.constant 2 : index
    return
  }
}

// -----
module {
  func.func @hoist_scf_for_with_unknown_trip_count_unknown_step(%arg0: index, %arg1: index, %arg2: index) {
    %c1 = arith.constant 1 : index
    return
  }
}

// -----
module {
  func.func @parallel_loop_with_invariant() {
    %c0 = arith.constant 0 : index
    %c10 = arith.constant 10 : index
    %c1 = arith.constant 1 : index
    %c7_i32 = arith.constant 7 : i32
    %c8_i32 = arith.constant 8 : i32
    return
  }
}

// -----
// the same
// -----
// the same
// -----
module {
  func.func private @make_val() -> index
  func.func @nested_uses_inside(%arg0: index, %arg1: index, %arg2: index) {
    %true = arith.constant true
    scf.for %arg3 = %arg0 to %arg1 step %arg2 {
      %0 = func.call @make_val() : () -> index
      %1 = func.call @make_val() : () -> index
    }
    return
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
module {
  func.func @no_speculate_divui(%arg0: i32, %arg1: i32, %arg2: index, %arg3: index, %arg4: index) {
    return
  }
}

// -----
module {
  func.func @no_speculate_divsi(%arg0: i32, %arg1: i32, %arg2: index, %arg3: index, %arg4: index) {
    return
  }
}

// -----
module {
  func.func @no_speculate_ceildivui(%arg0: i32, %arg1: i32, %arg2: index, %arg3: index, %arg4: index) {
    return
  }
}

// -----
module {
  func.func @no_speculate_ceildivsi(%arg0: i32, %arg1: i32, %arg2: index, %arg3: index, %arg4: index) {
    return
  }
}

// -----
module {
  func.func @no_speculate_divui_const(%arg0: i32, %arg1: index, %arg2: index, %arg3: index) {
    %c0_i32 = arith.constant 0 : i32
    return
  }
}

// -----
module {
  func.func @speculate_divui_const(%arg0: i32, %arg1: index, %arg2: index, %arg3: index) {
    %c5_i32 = arith.constant 5 : i32
    return
  }
}

// -----
module {
  func.func @no_speculate_ceildivui_const(%arg0: i32, %arg1: index, %arg2: index, %arg3: index) {
    %c0_i32 = arith.constant 0 : i32
    return
  }
}

// -----
module {
  func.func @speculate_ceildivui_const(%arg0: i32, %arg1: index, %arg2: index, %arg3: index) {
    %c5_i32 = arith.constant 5 : i32
    return
  }
}

// -----
module {
  func.func @no_speculate_divsi_const0(%arg0: i32, %arg1: i32, %arg2: index, %arg3: index, %arg4: index) {
    %c0_i32 = arith.constant 0 : i32
    return
  }
}

// -----
module {
  func.func @no_speculate_divsi_const_minus1(%arg0: i32, %arg1: i32, %arg2: index, %arg3: index, %arg4: index) {
    %c-1_i32 = arith.constant -1 : i32
    return
  }
}

// -----
module {
  func.func @speculate_divsi_const(%arg0: i32, %arg1: i32, %arg2: index, %arg3: index, %arg4: index) {
    %c5_i32 = arith.constant 5 : i32
    return
  }
}

// -----
module {
  func.func @no_speculate_ceildivsi_const0(%arg0: i32, %arg1: i32, %arg2: index, %arg3: index, %arg4: index) {
    %c0_i32 = arith.constant 0 : i32
    return
  }
}

// -----
module {
  func.func @no_speculate_ceildivsi_const_minus1(%arg0: i32, %arg1: i32, %arg2: index, %arg3: index, %arg4: index) {
    %c-1_i32 = arith.constant -1 : i32
    return
  }
}

// -----
module {
  func.func @speculate_ceildivsi_const(%arg0: i32, %arg1: i32, %arg2: index, %arg3: index, %arg4: index) {
    %c5_i32 = arith.constant 5 : i32
    return
  }
}

// -----
module {
  func.func @hoist_from_scf_while(%arg0: i32, %arg1: i32) -> i32 {
    %0 = scf.while (%arg2 = %arg1) : (i32) -> i32 {
      %c2_i32 = arith.constant 2 : i32
      %1 = arith.addi %arg0, %c2_i32 : i32
      %2 = arith.cmpi slt, %arg2, %1 : i32
      scf.condition(%2) %arg2 : i32
    } do {
    ^bb0(%arg2: i32):
      %c1_i32 = arith.constant 1 : i32
      %1 = arith.addi %c1_i32, %arg2 : i32
      scf.yield %1 : i32
    }
    return %0 : i32
  }
}

