// the same
// -----
module {
  func.func @switch(%arg0: i32, %arg1: i32) {
    cf.switch %arg0 : i32, [
      default: ^bb1,
      42: ^bb2,
      43: ^bb3
    ]
  ^bb1:  // pred: ^bb0
    return
  ^bb2:  // pred: ^bb0
    return
  ^bb3:  // pred: ^bb0
    return
  }
}

// -----
module {
  func.func @switch_i64(%arg0: i64, %arg1: i32) {
    cf.switch %arg0 : i64, [
      default: ^bb1,
      42: ^bb2,
      43: ^bb3
    ]
  ^bb1:  // pred: ^bb0
    return
  ^bb2:  // pred: ^bb0
    return
  ^bb3:  // pred: ^bb0
    return
  }
}

// -----
module {
  func.func @switch_result_number(%arg0: i32) {
    %0:2 = "test.op_with_two_results"() : () -> (i32, i32)
    cf.switch %arg0 : i32, [
      default: ^bb2,
      0: ^bb1
    ]
  ^bb1:  // pred: ^bb0
    return
  ^bb2:  // pred: ^bb0
    return
  }
}

// -----
// the same
