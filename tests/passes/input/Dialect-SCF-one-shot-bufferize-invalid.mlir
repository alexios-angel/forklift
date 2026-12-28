module {
  func.func @execute_region_multiple_yields(%arg0: tensor<5xf32>) -> tensor<5xf32> {
    %0 = scf.execute_region -> tensor<5xf32> {
      scf.yield %arg0 : tensor<5xf32>
    ^bb1(%1: tensor<5xf32>):  // no predecessors
      scf.yield %1 : tensor<5xf32>
    }
    return %0 : tensor<5xf32>
  }
}

// -----
module {
  func.func @execute_region_no_yield(%arg0: tensor<5xf32>) -> tensor<5xf32> {
    %0 = scf.execute_region -> tensor<5xf32> {
      cf.br ^bb1(%arg0 : tensor<5xf32>)
    ^bb1(%1: tensor<5xf32>):  // 2 preds: ^bb0, ^bb2
      cf.br ^bb2(%1 : tensor<5xf32>)
    ^bb2(%2: tensor<5xf32>):  // pred: ^bb1
      cf.br ^bb1(%2 : tensor<5xf32>)
    }
    return %0 : tensor<5xf32>
  }
}

