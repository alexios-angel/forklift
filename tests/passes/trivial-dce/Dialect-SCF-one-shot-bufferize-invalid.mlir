module {
  func.func @execute_region_multiple_yields(%arg0: tensor<5xf32>) -> tensor<5xf32> {
    %0 = scf.execute_region -> tensor<5xf32> {
      scf.yield %arg0 : tensor<5xf32>
    }
    return %0 : tensor<5xf32>
  }
}

// -----
// the same
