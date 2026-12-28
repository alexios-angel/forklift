module {
  func.func @single_branch(%arg0: tensor<5xf32>) -> tensor<5xf32> {
    return %arg0 : tensor<5xf32>
  }
}

// -----
module {
  func.func @diamond_branch(%arg0: i1, %arg1: tensor<5xf32>, %arg2: tensor<5xf32>) -> tensor<5xf32> {
    %0 = arith.select %arg0, %arg1, %arg2 : tensor<5xf32>
    return %0 : tensor<5xf32>
  }
}

