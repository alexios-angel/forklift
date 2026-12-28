module {
  func.func @dense_i32_1d() {
    "test.dummy"() {attr = dense<[1, 2, 3]> : tensor<3xi32>} : () -> ()
    return
  }
}

