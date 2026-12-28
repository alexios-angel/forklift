module {
  func.func @f(%arg0: f32 {test.erase_this_arg}, %arg1: f32 {test.erase_this_arg}) -> (f32, f32) {
    return %arg0, %arg1 : f32, f32
  }
}

