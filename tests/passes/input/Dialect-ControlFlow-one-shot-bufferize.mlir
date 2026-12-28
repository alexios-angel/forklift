module {
  func.func @br(%arg0: tensor<5xf32>) {
    %0 = scf.execute_region -> tensor<5xf32> {
      cf.br ^bb1(%arg0 : tensor<5xf32>)
    ^bb1(%1: tensor<5xf32>):  // pred: ^bb0
      scf.yield %1 : tensor<5xf32>
    }
    return
  }
}

