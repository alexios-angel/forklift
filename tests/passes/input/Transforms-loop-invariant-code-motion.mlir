module {
  func.func @hoist_scf_for_with_unknown_trip_count_unit_step(%arg0: index, %arg1: index) {
    %c1 = arith.constant 1 : index
    scf.for %arg2 = %arg0 to %arg1 step %c1 {
      scf.for %arg3 = %arg0 to %arg1 step %c1 {
      }
    }
    return
  }
}

// -----
module {
  func.func @hoist_scf_for_with_unknown_trip_count_non_unit_constant_step(%arg0: index, %arg1: index) {
    %c1 = arith.constant 1 : index
    %c2 = arith.constant 2 : index
    scf.for %arg2 = %arg0 to %arg1 step %c1 {
      scf.for %arg3 = %arg0 to %arg1 step %c2 {
      }
    }
    return
  }
}

// -----
module {
  func.func @hoist_scf_for_with_unknown_trip_count_unknown_step(%arg0: index, %arg1: index, %arg2: index) {
    %c1 = arith.constant 1 : index
    scf.for %arg3 = %arg0 to %arg1 step %c1 {
      scf.for %arg4 = %arg0 to %arg1 step %arg2 {
      }
    }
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
    scf.parallel (%arg0, %arg1) = (%c0, %c0) to (%c10, %c10) step (%c1, %c1) {
      %0 = arith.addi %c7_i32, %c8_i32 : i32
      %1 = arith.addi %arg0, %arg1 : index
      scf.reduce 
    }
    return
  }
}

// -----
module {
  func.func @hoist_invariant_scf_if_success(%arg0: index, %arg1: index, %arg2: index) -> i32 {
    %c0_i32 = arith.constant 0 : i32
    %c42_i32 = arith.constant 42 : i32
    %true = arith.constant true
    %0 = scf.for %arg3 = %arg0 to %arg1 step %arg2 iter_args(%arg4 = %c0_i32) -> (i32) {
      %1 = scf.if %true -> (i32) {
        %3 = arith.addi %c42_i32, %c42_i32 : i32
        scf.yield %3 : i32
      } else {
        %3 = ub.poison : i32
        scf.yield %3 : i32
      }
      %2 = arith.addi %arg4, %1 : i32
      scf.yield %2 : i32
    }
    return %0 : i32
  }
}

// -----
module {
  func.func @hoist_variant_scf_if_failure(%arg0: index, %arg1: index, %arg2: index) -> i32 {
    %c0_i32 = arith.constant 0 : i32
    %c42_i32 = arith.constant 42 : i32
    %c7 = arith.constant 7 : index
    %0 = scf.for %arg3 = %arg0 to %arg1 step %arg2 iter_args(%arg4 = %c0_i32) -> (i32) {
      %1 = arith.cmpi ult, %arg3, %c7 : index
      %2 = scf.if %1 -> (i32) {
        %4 = arith.addi %c42_i32, %c42_i32 : i32
        scf.yield %4 : i32
      } else {
        %4 = ub.poison : i32
        scf.yield %4 : i32
      }
      %3 = arith.addi %arg4, %2 : i32
      scf.yield %3 : i32
    }
    return %0 : i32
  }
}

// -----
module {
  func.func private @make_val() -> index
  func.func @nested_uses_inside(%arg0: index, %arg1: index, %arg2: index) {
    %true = arith.constant true
    scf.for %arg3 = %arg0 to %arg1 step %arg2 {
      %0 = func.call @make_val() : () -> index
      %1 = func.call @make_val() : () -> index
      %2 = scf.if %true -> (index) {
        scf.yield %0 : index
      } else {
        scf.yield %1 : index
      }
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
    scf.for %arg3 = %arg0 to %arg1 step %arg2 {
      %c5_i32 = arith.constant 5 : i32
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
    scf.for %arg5 = %arg2 to %arg3 step %arg4 {
      %0 = arith.divui %arg0, %arg1 : i32
    }
    return
  }
}

// -----
module {
  func.func @no_speculate_divsi(%arg0: i32, %arg1: i32, %arg2: index, %arg3: index, %arg4: index) {
    scf.for %arg5 = %arg2 to %arg3 step %arg4 {
      %0 = arith.divsi %arg0, %arg1 : i32
    }
    return
  }
}

// -----
module {
  func.func @no_speculate_ceildivui(%arg0: i32, %arg1: i32, %arg2: index, %arg3: index, %arg4: index) {
    scf.for %arg5 = %arg2 to %arg3 step %arg4 {
      %0 = arith.ceildivui %arg0, %arg1 : i32
    }
    return
  }
}

// -----
module {
  func.func @no_speculate_ceildivsi(%arg0: i32, %arg1: i32, %arg2: index, %arg3: index, %arg4: index) {
    scf.for %arg5 = %arg2 to %arg3 step %arg4 {
      %0 = arith.ceildivsi %arg0, %arg1 : i32
    }
    return
  }
}

// -----
module {
  func.func @no_speculate_divui_const(%arg0: i32, %arg1: index, %arg2: index, %arg3: index) {
    %c0_i32 = arith.constant 0 : i32
    scf.for %arg4 = %arg1 to %arg2 step %arg3 {
      %0 = arith.divui %arg0, %c0_i32 : i32
    }
    return
  }
}

// -----
module {
  func.func @speculate_divui_const(%arg0: i32, %arg1: index, %arg2: index, %arg3: index) {
    %c5_i32 = arith.constant 5 : i32
    scf.for %arg4 = %arg1 to %arg2 step %arg3 {
      %0 = arith.divui %arg0, %c5_i32 : i32
    }
    return
  }
}

// -----
module {
  func.func @no_speculate_ceildivui_const(%arg0: i32, %arg1: index, %arg2: index, %arg3: index) {
    %c0_i32 = arith.constant 0 : i32
    scf.for %arg4 = %arg1 to %arg2 step %arg3 {
      %0 = arith.ceildivui %arg0, %c0_i32 : i32
    }
    return
  }
}

// -----
module {
  func.func @speculate_ceildivui_const(%arg0: i32, %arg1: index, %arg2: index, %arg3: index) {
    %c5_i32 = arith.constant 5 : i32
    scf.for %arg4 = %arg1 to %arg2 step %arg3 {
      %0 = arith.ceildivui %arg0, %c5_i32 : i32
    }
    return
  }
}

// -----
module {
  func.func @no_speculate_divsi_const0(%arg0: i32, %arg1: i32, %arg2: index, %arg3: index, %arg4: index) {
    %c0_i32 = arith.constant 0 : i32
    scf.for %arg5 = %arg2 to %arg3 step %arg4 {
      %0 = arith.divsi %arg0, %c0_i32 : i32
    }
    return
  }
}

// -----
module {
  func.func @no_speculate_divsi_const_minus1(%arg0: i32, %arg1: i32, %arg2: index, %arg3: index, %arg4: index) {
    %c-1_i32 = arith.constant -1 : i32
    scf.for %arg5 = %arg2 to %arg3 step %arg4 {
      %0 = arith.divsi %arg0, %c-1_i32 : i32
    }
    return
  }
}

// -----
module {
  func.func @speculate_divsi_const(%arg0: i32, %arg1: i32, %arg2: index, %arg3: index, %arg4: index) {
    %c5_i32 = arith.constant 5 : i32
    scf.for %arg5 = %arg2 to %arg3 step %arg4 {
      %0 = arith.divsi %arg0, %c5_i32 : i32
    }
    return
  }
}

// -----
module {
  func.func @no_speculate_ceildivsi_const0(%arg0: i32, %arg1: i32, %arg2: index, %arg3: index, %arg4: index) {
    %c0_i32 = arith.constant 0 : i32
    scf.for %arg5 = %arg2 to %arg3 step %arg4 {
      %0 = arith.ceildivsi %arg0, %c0_i32 : i32
    }
    return
  }
}

// -----
module {
  func.func @no_speculate_ceildivsi_const_minus1(%arg0: i32, %arg1: i32, %arg2: index, %arg3: index, %arg4: index) {
    %c-1_i32 = arith.constant -1 : i32
    scf.for %arg5 = %arg2 to %arg3 step %arg4 {
      %0 = arith.ceildivsi %arg0, %c-1_i32 : i32
    }
    return
  }
}

// -----
module {
  func.func @speculate_ceildivsi_const(%arg0: i32, %arg1: i32, %arg2: index, %arg3: index, %arg4: index) {
    %c5_i32 = arith.constant 5 : i32
    scf.for %arg5 = %arg2 to %arg3 step %arg4 {
      %0 = arith.ceildivsi %arg0, %c5_i32 : i32
    }
    return
  }
}

// -----
module {
  func.func @hoist_from_scf_while(%arg0: i32, %arg1: i32) -> i32 {
    %0 = scf.while (%arg2 = %arg1) : (i32) -> i32 {
      %c2_i32 = arith.constant 2 : i32
      %c10_i32 = arith.constant 10 : i32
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

