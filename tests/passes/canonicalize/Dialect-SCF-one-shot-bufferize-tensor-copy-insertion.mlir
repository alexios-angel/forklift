module {
  func.func @scf_for(%arg0: tensor<?xf32>, %arg1: tensor<?xf32>, %arg2: index, %arg3: index, %arg4: index) -> (tensor<?xf32>, tensor<?xf32>) {
    return %arg0, %arg1 : tensor<?xf32>, tensor<?xf32>
  }
}

// -----
// the same
