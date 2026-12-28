module {
  func.func @test1(%arg0: f32, %arg1: f32, %arg2: f32) {
    return
  }
}

// -----
// the same
// -----
// the same
// -----
module {
  func.func @test4(%arg0: f32) -> f32 {
    %cst = arith.constant 1.000000e+00 : f32
    %0 = arith.addf %arg0, %cst : f32
    return %0 : f32
  }
}

