module {
  func.func @f(%arg0: f32) {
    return
  }
}

// -----
// the same
// -----
// the same
// -----
module {
  func.func @f(%arg0: f32) {
    "test.region"() ({
    ^bb0:
    }) : () -> ()
    return
  }
}

// -----
// the same
// -----
// the same
// -----
// the same
// -----
// the same
