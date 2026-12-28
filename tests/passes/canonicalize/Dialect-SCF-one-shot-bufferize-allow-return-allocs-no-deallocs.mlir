module {
  func.func @different_before_after_args() -> tensor<f32> {
    %cst = arith.constant dense<0.000000e+00> : tensor<f32>
    return %cst : tensor<f32>
  }
}

