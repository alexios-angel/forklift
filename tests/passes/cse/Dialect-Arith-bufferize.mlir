// the same
// -----
// the same
// -----
module {
  func.func @duplicate_constants() -> (tensor<3x4xf32>, tensor<3x4xf32>) {
    %cst = arith.constant dense<7.000000e+00> : tensor<3x4xf32>
    return %cst, %cst : tensor<3x4xf32>, tensor<3x4xf32>
  }
}

// -----
// the same
// -----
module {
  func.func @non_tensor() {
    return
  }
}

// -----
// the same
// -----
// the same
