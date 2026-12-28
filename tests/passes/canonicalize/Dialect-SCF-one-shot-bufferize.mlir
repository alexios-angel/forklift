module {
  func.func @scf_for_yield_non_equivalent(%arg0: tensor<?xf32>, %arg1: index, %arg2: index, %arg3: index) -> tensor<?xf32> {
    return %arg0 : tensor<?xf32>
  }
}

