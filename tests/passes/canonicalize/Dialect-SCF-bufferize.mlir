module {
  func.func @if(%arg0: i1, %arg1: tensor<?xf32>, %arg2: tensor<?xf32>) -> tensor<?xf32> {
    %0 = arith.select %arg0, %arg1, %arg2 : tensor<?xf32>
    return %0 : tensor<?xf32>
  }
}

// -----
module {
  func.func @for(%arg0: tensor<f32>, %arg1: index, %arg2: index, %arg3: index) -> tensor<f32> {
    return %arg0 : tensor<f32>
  }
}

// -----
module {
  func.func @if_correct_recursive_legalization_behavior(%arg0: i1, %arg1: tensor<f32>) -> tensor<f32> {
    %0 = scf.if %arg0 -> (tensor<f32>) {
      %1 = "test.munge_tensor"(%arg1) : (tensor<f32>) -> tensor<f32>
      scf.yield %1 : tensor<f32>
    } else {
      %1 = "test.munge_tensor"(%arg1) : (tensor<f32>) -> tensor<f32>
      scf.yield %1 : tensor<f32>
    }
    return %0 : tensor<f32>
  }
}

// -----
module {
  func.func @for_correct_recursive_legalization_behavior(%arg0: tensor<f32>, %arg1: index) -> tensor<f32> {
    return %arg0 : tensor<f32>
  }
}

// -----
module {
  func.func @bufferize_while(%arg0: i64, %arg1: i64, %arg2: tensor<f32>) -> (i64, tensor<f32>) {
    %c2_i64 = arith.constant 2 : i64
    %0 = scf.while (%arg3 = %arg0) : (i64) -> i64 {
      %1 = arith.cmpi slt, %arg3, %arg1 : i64
      scf.condition(%1) %arg3 : i64
    } do {
    ^bb0(%arg3: i64):
      %1 = arith.muli %arg3, %c2_i64 : i64
      scf.yield %1 : i64
    }
    return %0, %arg2 : i64, tensor<f32>
  }
}

