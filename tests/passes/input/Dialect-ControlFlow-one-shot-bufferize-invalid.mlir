module {
  func.func @cannot_infer_type() {
    return
  ^bb1(%0: tensor<5xf32>):  // pred: ^bb1
    cf.br ^bb1(%0 : tensor<5xf32>)
  }
}

