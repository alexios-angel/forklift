module {
  func.func @hoist_scf_for_with_unknown_trip_count_unit_step(%arg0: index, %arg1: index) {
    %c1 = arith.constant 1 : index
    scf.for %arg2 = %arg0 to %arg1 step %c1 {
    }
    scf.for %arg2 = %arg0 to %arg1 step %c1 {
    }
    return
  }
}

// -----
// the same
// -----
// the same
// -----
module {
  func.func @parallel_loop_with_invariant() {
    %c0 = arith.constant 0 : index
    %c10 = arith.constant 10 : index
    %c1 = arith.constant 1 : index
    %c7_i32 = arith.constant 7 : i32
    %c8_i32 = arith.constant 8 : i32
    %0 = arith.addi %c7_i32, %c8_i32 : i32
    scf.parallel (%arg0, %arg1) = (%c0, %c0) to (%c10, %c10) step (%c1, %c1) {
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
    %0 = scf.if %true -> (i32) {
      %2 = arith.addi %c42_i32, %c42_i32 : i32
      scf.yield %2 : i32
    } else {
      %2 = ub.poison : i32
      scf.yield %2 : i32
    }
    %1 = scf.for %arg3 = %arg0 to %arg1 step %arg2 iter_args(%arg4 = %c0_i32) -> (i32) {
      %2 = arith.addi %arg4, %0 : i32
      scf.yield %2 : i32
    }
    return %1 : i32
  }
}

// -----
// the same
// -----
// the same
// -----
module {
  func.func @invariant_subgraph(%arg0: index, %arg1: index, %arg2: index, %arg3: i32) {
    %0 = arith.addi %arg3, %arg3 : i32
    %1 = arith.addi %arg3, %0 : i32
    scf.for %arg4 = %arg0 to %arg1 step %arg2 {
      "test.sink"(%1) : (i32) -> ()
    }
    return
  }
}

// -----
// the same
// -----
// the same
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
  func.func @speculate_divui_const(%arg0: i32, %arg1: index, %arg2: index, %arg3: index) {
    %c5_i32 = arith.constant 5 : i32
    %0 = arith.divui %arg0, %c5_i32 : i32
    scf.for %arg4 = %arg1 to %arg2 step %arg3 {
    }
    return
  }
}

// -----
// the same
// -----
module {
  func.func @speculate_ceildivui_const(%arg0: i32, %arg1: index, %arg2: index, %arg3: index) {
    %c5_i32 = arith.constant 5 : i32
    %0 = arith.ceildivui %arg0, %c5_i32 : i32
    scf.for %arg4 = %arg1 to %arg2 step %arg3 {
    }
    return
  }
}

// -----
// the same
// -----
// the same
// -----
module {
  func.func @speculate_divsi_const(%arg0: i32, %arg1: i32, %arg2: index, %arg3: index, %arg4: index) {
    %c5_i32 = arith.constant 5 : i32
    %0 = arith.divsi %arg0, %c5_i32 : i32
    scf.for %arg5 = %arg2 to %arg3 step %arg4 {
    }
    return
  }
}

// -----
// the same
// -----
// the same
// -----
module {
  func.func @speculate_ceildivsi_const(%arg0: i32, %arg1: i32, %arg2: index, %arg3: index, %arg4: index) {
    %c5_i32 = arith.constant 5 : i32
    %0 = arith.ceildivsi %arg0, %c5_i32 : i32
    scf.for %arg5 = %arg2 to %arg3 step %arg4 {
    }
    return
  }
}

// -----
module {
  func.func @hoist_from_scf_while(%arg0: i32, %arg1: i32) -> i32 {
    %c2_i32 = arith.constant 2 : i32
    %c10_i32 = arith.constant 10 : i32
    %0 = arith.addi %arg0, %c2_i32 : i32
    %c1_i32 = arith.constant 1 : i32
    %1 = scf.while (%arg2 = %arg1) : (i32) -> i32 {
      %2 = arith.cmpi slt, %arg2, %0 : i32
      scf.condition(%2) %arg2 : i32
    } do {
    ^bb0(%arg2: i32):
      %2 = arith.addi %c1_i32, %arg2 : i32
      scf.yield %2 : i32
    }
    return %1 : i32
  }
}

