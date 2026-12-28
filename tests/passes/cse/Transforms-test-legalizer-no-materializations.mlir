module {
  func.func @dropped_input_in_use(%arg0: i16, %arg1: i64) {
    "work"(%arg0) : (i16) -> ()
  }
}

// -----
module {
  func.func @test_lookup_without_converter() {
    %0 = "test.replace_with_valid_producer"() {type = i16} : () -> i64
    "test.replace_with_valid_consumer"(%0) {with_converter} : (i64) -> ()
    "test.replace_with_valid_consumer"(%0) : (i64) -> ()
    return
  }
}

// -----
module {
  func.func @remap_moved_region_args() {
    "test.region"() ({
    ^bb0(%arg0: i64, %arg1: i16, %arg2: i64, %arg3: f32):
      "test.invalid"(%arg0, %arg2, %arg3) : (i64, i64, f32) -> ()
    }) : () -> ()
    return
  }
}

// -----
module {
  func.func @remap_cloned_region_args() {
    "test.region"() ({
    ^bb0(%arg0: i64, %arg1: i16, %arg2: i64, %arg3: f32):
      "test.invalid"(%arg0, %arg2, %arg3) : (i64, i64, f32) -> ()
    }) {legalizer.should_clone} : () -> ()
    return
  }
}

