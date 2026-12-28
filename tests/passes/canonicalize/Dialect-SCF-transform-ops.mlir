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
module {
  func.func @test_structural_conversion_patterns(%arg0: tensor<f32>) -> tensor<f32> {
    %c0 = arith.constant 0 : index
    %c1 = arith.constant 1 : index
    %c10 = arith.constant 10 : index
    %0 = scf.for %arg1 = %c0 to %c10 step %c1 iter_args(%arg2 = %arg0) -> (tensor<f32>) {
      %1 = "test.foo"(%arg2) : (tensor<f32>) -> tensor<f32>
      scf.yield %1 : tensor<f32>
    }
    return %0 : tensor<f32>
  }
}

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

