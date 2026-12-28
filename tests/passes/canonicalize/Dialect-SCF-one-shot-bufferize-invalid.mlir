module {
  func.func @execute_region_multiple_yields(%arg0: tensor<5xf32>) -> tensor<5xf32> {
    return %arg0 : tensor<5xf32>
  }
}

// -----
module {
  func.func @execute_region_no_yield(%arg0: tensor<5xf32>) -> tensor<5xf32> {
    cf.br ^bb1
  ^bb1:  // 2 preds: ^bb0, ^bb1
    cf.br ^bb1
  }
}

