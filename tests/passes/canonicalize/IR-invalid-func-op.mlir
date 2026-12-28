module {
  func.func @f(%arg0: i64 {test.invalid_attr}) {
    return
  }
}

// -----
module {
  func.func @f(%arg0: i64) -> (i64 {test.invalid_attr}) {
    return %arg0 : i64
  }
}

