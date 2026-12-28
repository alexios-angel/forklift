module {
  func.func @loop_outline_op(%arg0: index, %arg1: index, %arg2: index) {
    return
  }
}

// -----
module {
  func.func @loop_peel_op() {
    return
  }
}

// -----
module {
  func.func @loop_peel_first_iter_op() {
    return
  }
}

// -----
module {
  func.func @loop_unroll_op() {
    return
  }
}

// -----
module {
  func.func @loop_unroll_and_jam_op() {
    return
  }
}

// -----
module {
  func.func @loop_unroll_and_jam_op() {
    return
  }
}

// -----
module {
  func.func @loop_unroll_and_jam_op() {
    return
  }
}

// -----
// the same
// -----
module {
  func.func @test_promote_if_one_iteration_dynamic(%arg0: index, %arg1: index) -> index {
    %c0 = arith.constant 0 : index
    %0 = scf.for %arg2 = %c0 to %arg1 step %arg1 iter_args(%arg3 = %arg0) -> (index) {
      %1 = "test.foo"(%arg0) : (index) -> index
      scf.yield %1 : index
    }
    return %0 : index
  }
}

// -----
// the same
// -----
module {
  func.func @coalesce_i32_loops() {
    return
  }
}

// -----
module {
  func.func @loop_unroll_and_jam_zero_trip_count() {
    return
  }
}

