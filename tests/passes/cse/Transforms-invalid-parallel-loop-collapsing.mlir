module {
  func.func @too_few_iters(%arg0: index, %arg1: index, %arg2: index) {
    return
  }
}

// -----
module {
  func.func @too_many_iters(%arg0: index, %arg1: index, %arg2: index) {
    return
  }
}

