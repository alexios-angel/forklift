module {
  func.func @loop_outline_op(%arg0: index, %arg1: index, %arg2: index) {
    scf.for %arg3 = %arg0 to %arg1 step %arg2 {
      scf.for %arg4 = %arg0 to %arg1 step %arg2 {
        %0 = arith.addi %arg3, %arg4 : index
      }
    }
    scf.for %arg3 = %arg0 to %arg1 step %arg2 {
      %0 = arith.addi %arg3, %arg3 : index
    }
    return
  }
}

// -----
module {
  func.func @loop_peel_op() {
    %c0 = arith.constant 0 : index
    %c41 = arith.constant 41 : index
    %c5 = arith.constant 5 : index
    scf.for %arg0 = %c0 to %c41 step %c5 {
      %0 = arith.addi %arg0, %arg0 : index
    }
    return
  }
}

// -----
module {
  func.func @loop_peel_first_iter_op() {
    %c0 = arith.constant 0 : index
    %c41 = arith.constant 41 : index
    %c5 = arith.constant 5 : index
    scf.for %arg0 = %c0 to %c41 step %c5 {
      %0 = arith.addi %arg0, %arg0 : index
    }
    return
  }
}

// -----
module {
  func.func @loop_unroll_op() {
    %c0 = arith.constant 0 : index
    %c42 = arith.constant 42 : index
    %c5 = arith.constant 5 : index
    scf.for %arg0 = %c0 to %c42 step %c5 {
      %0 = arith.addi %arg0, %arg0 : index
    }
    return
  }
}

// -----
module {
  func.func @loop_unroll_and_jam_op() {
    %c0 = arith.constant 0 : index
    %c40 = arith.constant 40 : index
    %c2 = arith.constant 2 : index
    scf.for %arg0 = %c0 to %c40 step %c2 {
      %0 = arith.addi %arg0, %arg0 : index
    }
    return
  }
}

// -----
module {
  func.func @loop_unroll_and_jam_op() {
    %c0 = arith.constant 0 : index
    %c4 = arith.constant 4 : index
    %c2 = arith.constant 2 : index
    scf.for %arg0 = %c0 to %c4 step %c2 {
      %0 = arith.addi %arg0, %arg0 : index
    }
    return
  }
}

// -----
module {
  func.func @loop_unroll_and_jam_op() {
    %c0 = arith.constant 0 : index
    %c4 = arith.constant 4 : index
    %c2 = arith.constant 2 : index
    scf.for %arg0 = %c0 to %c4 step %c2 {
    }
    return
  }
}

// -----
module {
  func.func @test_promote_if_one_iteration(%arg0: index) -> index {
    %c0 = arith.constant 0 : index
    %c1 = arith.constant 1 : index
    %0 = scf.for %arg1 = %c0 to %c1 step %c1 iter_args(%arg2 = %arg0) -> (index) {
      %1 = "test.foo"(%arg0) : (index) -> index
      scf.yield %1 : index
    }
    return %0 : index
  }
}

// -----
module {
  func.func @test_promote_if_one_iteration_dynamic(%arg0: index, %arg1: index) -> index {
    %c0 = arith.constant 0 : index
    %c1 = arith.constant 1 : index
    %0 = scf.for %arg2 = %c0 to %arg1 step %arg1 iter_args(%arg3 = %arg0) -> (index) {
      %1 = "test.foo"(%arg0) : (index) -> index
      scf.yield %1 : index
    }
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
    %c0_i32 = arith.constant 0 : i32
    %c128_i32 = arith.constant 128 : i32
    %c2_i32 = arith.constant 2 : i32
    %c64_i32 = arith.constant 64 : i32
    scf.for %arg0 = %c0_i32 to %c128_i32 step %c2_i32  : i32 {
      scf.for %arg1 = %c0_i32 to %c64_i32 step %c2_i32  : i32 {
        %0 = arith.addi %arg0, %arg1 : i32
      }
    } {coalesce}
    return
  }
}

// -----
module {
  func.func @loop_unroll_and_jam_zero_trip_count() {
    %c0 = arith.constant 0 : index
    scf.for %arg0 = %c0 to %c0 step %c0 {
      %0 = arith.addi %arg0, %arg0 : index
    }
    return
  }
}

