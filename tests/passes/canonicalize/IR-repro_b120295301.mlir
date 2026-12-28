module {
  func.func @testType(%arg0: tensor<1x224x224x3xf32>) -> tensor<96xf32> {
    %cst = arith.constant dense<1.000000e-01> : tensor<96xf32>
    return %cst : tensor<96xf32>
  }
}

