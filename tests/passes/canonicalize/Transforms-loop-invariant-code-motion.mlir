module {
  func.func @hoist_scf_for_with_unknown_trip_count_unit_step(%arg0: index, %arg1: index) {
    return
  }
}

// -----
module {
  func.func @hoist_scf_for_with_unknown_trip_count_non_unit_constant_step(%arg0: index, %arg1: index) {
    return
  }
}

// -----
module {
  func.func @hoist_scf_for_with_unknown_trip_count_unknown_step(%arg0: index, %arg1: index, %arg2: index) {
    return
  }
}

// -----
module {
  func.func @parallel_loop_with_invariant() {
    return
  }
}

// -----
module {
  func.func @hoist_invariant_scf_if_success(%arg0: index, %arg1: index, %arg2: index) -> i32 {
    %c84_i32 = arith.constant 84 : i32
    %c0_i32 = arith.constant 0 : i32
    %0 = scf.for %arg3 = %arg0 to %arg1 step %arg2 iter_args(%arg4 = %c0_i32) -> (i32) {
      %1 = arith.addi %arg4, %c84_i32 : i32
      scf.yield %1 : i32
    }
    return %0 : i32
  }
}

// -----
module {
  func.func @hoist_variant_scf_if_failure(%arg0: index, %arg1: index, %arg2: index) -> i32 {
    %c84_i32 = arith.constant 84 : i32
    %c0_i32 = arith.constant 0 : i32
    %0 = scf.for %arg3 = %arg0 to %arg1 step %arg2 iter_args(%arg4 = %c0_i32) -> (i32) {
      %1 = arith.addi %arg4, %c84_i32 : i32
      scf.yield %1 : i32
    }
    return %0 : i32
  }
}

// -----
module {
  func.func private @make_val() -> index
  func.func @nested_uses_inside(%arg0: index, %arg1: index, %arg2: index) {
    scf.for %arg3 = %arg0 to %arg1 step %arg2 {
      %0 = func.call @make_val() : () -> index
      %1 = func.call @make_val() : () -> index
    }
    return
  }
}

// -----
module {
  func.func @invariant_subgraph(%arg0: index, %arg1: index, %arg2: index, %arg3: i32) {
    scf.for %arg4 = %arg0 to %arg1 step %arg2 {
      %0 = arith.addi %arg3, %arg3 : i32
      %1 = arith.addi %arg3, %0 : i32
      "test.sink"(%1) : (i32) -> ()
    }
    return
  }
}

// -----
module {
  func.func @test_always_speculatable_op(%arg0: index, %arg1: index, %arg2: index) {
    scf.for %arg3 = %arg0 to %arg1 step %arg2 {
      %0 = "test.always_speculatable_op"() : () -> i32
    }
    return
  }
}

// -----
module {
  func.func @test_never_speculatable_op(%arg0: index, %arg1: index, %arg2: index) {
    scf.for %arg3 = %arg0 to %arg1 step %arg2 {
      %0 = "test.never_speculatable_op"() : () -> i32
    }
    return
  }
}

// -----
module {
  func.func @test_conditionally_speculatable_op_success(%arg0: index, %arg1: index, %arg2: index) {
    %c5_i32 = arith.constant 5 : i32
    scf.for %arg3 = %arg0 to %arg1 step %arg2 {
      %0 = "test.conditionally_speculatable_op"(%c5_i32) : (i32) -> i32
    }
    return
  }
}

// -----
module {
  func.func @test_conditionally_speculatable_op_failure(%arg0: index, %arg1: index, %arg2: index, %arg3: i32) {
    %c5_i32 = arith.constant 5 : i32
    %0 = arith.addi %arg3, %c5_i32 : i32
    scf.for %arg4 = %arg0 to %arg1 step %arg2 {
      %1 = "test.conditionally_speculatable_op"(%0) : (i32) -> i32
    }
    return
  }
}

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
    return
  }
}

// -----
module {
  func.func @speculate_divui_const(%arg0: i32, %arg1: index, %arg2: index, %arg3: index) {
    return
  }
}

// -----
module {
  func.func @no_speculate_ceildivui_const(%arg0: i32, %arg1: index, %arg2: index, %arg3: index) {
    return
  }
}

// -----
module {
  func.func @speculate_ceildivui_const(%arg0: i32, %arg1: index, %arg2: index, %arg3: index) {
    return
  }
}

// -----
module {
  func.func @no_speculate_divsi_const0(%arg0: i32, %arg1: i32, %arg2: index, %arg3: index, %arg4: index) {
    return
  }
}

// -----
module {
  func.func @no_speculate_divsi_const_minus1(%arg0: i32, %arg1: i32, %arg2: index, %arg3: index, %arg4: index) {
    return
  }
}

// -----
module {
  func.func @speculate_divsi_const(%arg0: i32, %arg1: i32, %arg2: index, %arg3: index, %arg4: index) {
    return
  }
}

// -----
module {
  func.func @no_speculate_ceildivsi_const0(%arg0: i32, %arg1: i32, %arg2: index, %arg3: index, %arg4: index) {
    return
  }
}

// -----
module {
  func.func @no_speculate_ceildivsi_const_minus1(%arg0: i32, %arg1: i32, %arg2: index, %arg3: index, %arg4: index) {
    return
  }
}

// -----
module {
  func.func @speculate_ceildivsi_const(%arg0: i32, %arg1: i32, %arg2: index, %arg3: index, %arg4: index) {
    return
  }
}

// -----
module {
  func.func @hoist_from_scf_while(%arg0: i32, %arg1: i32) -> i32 {
    %c1_i32 = arith.constant 1 : i32
    %c2_i32 = arith.constant 2 : i32
    %0 = scf.while (%arg2 = %arg1) : (i32) -> i32 {
      %1 = arith.addi %arg0, %c2_i32 : i32
      %2 = arith.cmpi slt, %arg2, %1 : i32
      scf.condition(%2) %arg2 : i32
    } do {
    ^bb0(%arg2: i32):
      %1 = arith.addi %arg2, %c1_i32 : i32
      scf.yield %1 : i32
    }
    return %0 : i32
  }
}

