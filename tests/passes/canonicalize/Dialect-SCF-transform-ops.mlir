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
module {
  func.func @test_promote_if_one_iteration(%arg0: index) -> index {
    %0 = "test.foo"(%arg0) : (index) -> index
    return %0 : index
  }
}

// -----
module {
  func.func @test_promote_if_one_iteration_dynamic(%arg0: index, %arg1: index) -> index {
    %0 = "test.foo"(%arg0) : (index) -> index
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

