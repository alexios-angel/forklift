module {
  func.func @dead_function_b() {
    return
  }
}

// -----
module {
  func.func @live_function_b() {
    return
  }
}

