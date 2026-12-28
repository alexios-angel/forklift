module {
  func.func @loop_unroll_and_jam_unsupported_trip_count_not_multiple_of_factor() {
    return
  }
}

// -----
// the same
// -----
module {
  func.func @loop_unroll_and_jam_unsupported_dynamic_trip_count(%arg0: index) {
    return
  }
}

// -----
// the same
// -----
module {
  func.func @test_loop_peeling_not_beneficial() {
    return
  }
}

