module {
  func.func @loop_unroll_and_jam_unsupported_trip_count_not_multiple_of_factor() {
    %c0 = arith.constant 0 : index
    %c40 = arith.constant 40 : index
    %c2 = arith.constant 2 : index
    return
  }
}

// -----
// the same
// -----
module {
  func.func @loop_unroll_and_jam_unsupported_dynamic_trip_count(%arg0: index) {
    %c0 = arith.constant 0 : index
    %c2 = arith.constant 2 : index
    return
  }
}

// -----
// the same
// -----
module {
  func.func @test_loop_peeling_not_beneficial() {
    %c0 = arith.constant 0 : index
    %c40 = arith.constant 40 : index
    %c5 = arith.constant 5 : index
    return
  }
}

