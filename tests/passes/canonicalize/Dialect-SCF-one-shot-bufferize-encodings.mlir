// the same
// -----
module {
  func.func @scf_execute_region(%arg0: tensor<128xf32, 1 : i64>) -> tensor<128xf32, 1 : i64> {
    %0 = "some.use"(%arg0) : (tensor<128xf32, 1 : i64>) -> tensor<128xf32, 1 : i64>
    return %0 : tensor<128xf32, 1 : i64>
  }
}

