module {
  func.func @testMatchingTypes(%arg0: i32) {
    return
  }
}

// -----
module {
  func.func @testNonMatchingTypes(%arg0: i32) {
    return
  }
}

