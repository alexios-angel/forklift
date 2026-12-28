module {
  func.func @correct_variadic_operand(%arg0: tensor<f32>, %arg1: f32) {
    "test.mixed_normal_variadic_operand"(%arg0, %arg0, %arg0, %arg0, %arg0) : (tensor<f32>, tensor<f32>, tensor<f32>, tensor<f32>, tensor<f32>) -> ()
    return
  }
}

// -----
module {
  func.func @error_in_first_variadic_operand(%arg0: tensor<f32>, %arg1: f32) {
    "test.mixed_normal_variadic_operand"(%arg0, %arg1, %arg0, %arg0, %arg0) : (tensor<f32>, f32, tensor<f32>, tensor<f32>, tensor<f32>) -> ()
    return
  }
}

// -----
module {
  func.func @error_in_normal_operand(%arg0: tensor<f32>, %arg1: f32) {
    "test.mixed_normal_variadic_operand"(%arg0, %arg0, %arg1, %arg0, %arg0) : (tensor<f32>, tensor<f32>, f32, tensor<f32>, tensor<f32>) -> ()
    return
  }
}

// -----
module {
  func.func @error_in_second_variadic_operand(%arg0: tensor<f32>, %arg1: f32) {
    "test.mixed_normal_variadic_operand"(%arg0, %arg0, %arg0, %arg1, %arg0) : (tensor<f32>, tensor<f32>, tensor<f32>, f32, tensor<f32>) -> ()
    return
  }
}

// -----
module {
  func.func @testfunc(%arg0: i32) {
    return
  }
}

