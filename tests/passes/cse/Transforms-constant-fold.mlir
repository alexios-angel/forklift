// the same
// -----
// the same
// -----
module {
  func.func @addf_dense_tensor() -> tensor<4xf32> {
    %cst = arith.constant dense<[1.500000e+00, 2.500000e+00, 3.500000e+00, 4.500000e+00]> : tensor<4xf32>
    %0 = arith.addf %cst, %cst : tensor<4xf32>
    return %0 : tensor<4xf32>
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
// -----
// the same
// -----
// the same
// -----
// the same
// -----
// the same
// -----
// the same
// -----
// the same
// -----
// the same
// -----
// the same
// -----
// the same
// -----
// the same
// -----
// the same
// -----
// the same
// -----
// the same
// -----
// the same
// -----
// the same
// -----
// the same
// -----
// the same
// -----
// the same
// -----
// the same
// -----
// the same
// -----
// the same
// -----
// the same
// -----
// the same
// -----
// the same
// -----
// the same
// -----
// the same
// -----
// the same
