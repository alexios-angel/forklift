module {
  func.func @loop_outline_op(%arg0: index, %arg1: index, %arg2: index) {
    return
  }
}

// -----
module {
  func.func @loop_peel_op() {
    %c0 = arith.constant 0 : index
    %c41 = arith.constant 41 : index
    %c5 = arith.constant 5 : index
    return
  }
}

// -----
module {
  func.func @loop_peel_first_iter_op() {
    %c0 = arith.constant 0 : index
    %c41 = arith.constant 41 : index
    %c5 = arith.constant 5 : index
    return
  }
}

// -----
module {
  func.func @loop_unroll_op() {
    %c0 = arith.constant 0 : index
    %c42 = arith.constant 42 : index
    %c5 = arith.constant 5 : index
    return
  }
}

// -----
module {
  func.func @loop_unroll_and_jam_op() {
    %c0 = arith.constant 0 : index
    %c40 = arith.constant 40 : index
    %c2 = arith.constant 2 : index
    return
  }
}

// -----
module {
  func.func @loop_unroll_and_jam_op() {
    %c0 = arith.constant 0 : index
    %c4 = arith.constant 4 : index
    %c2 = arith.constant 2 : index
    return
  }
}

// -----
module {
  func.func @loop_unroll_and_jam_op() {
    %c0 = arith.constant 0 : index
    %c4 = arith.constant 4 : index
    %c2 = arith.constant 2 : index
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
    %c0_i32 = arith.constant 0 : i32
    %c128_i32 = arith.constant 128 : i32
    %c2_i32 = arith.constant 2 : i32
    %c64_i32 = arith.constant 64 : i32
    return
  }
}

// -----
module {
  func.func @loop_unroll_and_jam_zero_trip_count() {
    %c0 = arith.constant 0 : index
    return
  }
}

