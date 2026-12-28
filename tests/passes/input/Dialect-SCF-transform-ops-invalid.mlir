module {
  func.func @loop_unroll_and_jam_unsupported_trip_count_not_multiple_of_factor() {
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
  func.func @loop_unroll_and_jam_unsupported_loop_with_results() -> index {
    %c0 = arith.constant 0 : index
    %c40 = arith.constant 40 : index
    %c2 = arith.constant 2 : index
    %0 = scf.for %arg0 = %c0 to %c40 step %c2 iter_args(%arg1 = %c0) -> (index) {
      %1 = arith.addi %arg0, %arg0 : index
      scf.yield %1 : index
    }
    return %0 : index
  }
}

// -----
module {
  func.func @loop_unroll_and_jam_unsupported_dynamic_trip_count(%arg0: index) {
    %c0 = arith.constant 0 : index
    %c2 = arith.constant 2 : index
    scf.for %arg1 = %c0 to %arg0 step %c2 {
      %0 = arith.addi %arg1, %arg1 : index
    }
    return
  }
}

// -----
module {
  func.func private @cond() -> i1
  func.func private @body()
  func.func @loop_outline_op_multi_region() {
    scf.while : () -> () {
      %0 = func.call @cond() : () -> i1
      scf.condition(%0)
    } do {
      func.call @body() : () -> ()
      scf.yield
    }
    return
  }
}

// -----
module {
  func.func @test_loop_peeling_not_beneficial() {
    %c0 = arith.constant 0 : index
    %c40 = arith.constant 40 : index
    %c5 = arith.constant 5 : index
    scf.for %arg0 = %c0 to %c40 step %c5 {
      %0 = arith.addi %arg0, %arg0 : index
    }
    return
  }
}

