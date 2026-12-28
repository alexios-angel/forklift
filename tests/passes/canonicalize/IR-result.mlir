module {
  func.func @correct_variadic_result() -> tensor<f32> {
    %0:5 = "test.mixed_normal_variadic_result"() : () -> (tensor<f32>, tensor<f32>, tensor<f32>, tensor<f32>, tensor<f32>)
    return %0#4 : tensor<f32>
  }
}

// -----
module {
  func.func @error_in_first_variadic_result() -> tensor<f32> {
    %0:5 = "test.mixed_normal_variadic_result"() : () -> (tensor<f32>, f32, tensor<f32>, tensor<f32>, tensor<f32>)
    return %0#4 : tensor<f32>
  }
}

// -----
module {
  func.func @error_in_normal_result() -> tensor<f32> {
    %0:5 = "test.mixed_normal_variadic_result"() : () -> (tensor<f32>, tensor<f32>, f32, tensor<f32>, tensor<f32>)
    return %0#4 : tensor<f32>
  }
}

// -----
module {
  func.func @error_in_second_variadic_result() -> tensor<f32> {
    %0:5 = "test.mixed_normal_variadic_result"() : () -> (tensor<f32>, tensor<f32>, tensor<f32>, f32, tensor<f32>)
    return %0#4 : tensor<f32>
  }
}

