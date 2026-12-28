module {
  func.func @test1(%arg0: f32, %arg1: f32, %arg2: f32) {
    %0 = arith.addf %arg0, %arg2 : f32
    %1 = arith.addf %arg2, %arg1 : f32
    %2 = arith.mulf %arg0, %1 : f32
    %3 = arith.mulf %2, %0 : f32
    %4 = arith.mulf %3, %3 : f32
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

