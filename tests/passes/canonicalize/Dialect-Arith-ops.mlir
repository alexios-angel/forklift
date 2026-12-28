// the same
// -----
// the same
// -----
// the same
// -----
// the same
// -----
module {
  func.func @test_addui_extended(%arg0: i64, %arg1: i64) -> i64 {
    %0 = arith.addi %arg0, %arg1 : i64
    return %0 : i64
  }
}

// -----
module {
  func.func @test_addui_extended_tensor(%arg0: tensor<8x8xi64>, %arg1: tensor<8x8xi64>) -> tensor<8x8xi64> {
    %0 = arith.addi %arg0, %arg1 : tensor<8x8xi64>
    return %0 : tensor<8x8xi64>
  }
}

// -----
module {
  func.func @test_addui_extended_vector(%arg0: vector<8xi64>, %arg1: vector<8xi64>) -> vector<8xi64> {
    %0 = arith.addi %arg0, %arg1 : vector<8xi64>
    return %0 : vector<8xi64>
  }
}

// -----
module {
  func.func @test_addui_extended_scalable_vector(%arg0: vector<[8]xi64>, %arg1: vector<[8]xi64>) -> vector<[8]xi64> {
    %0 = arith.addi %arg0, %arg1 : vector<[8]xi64>
    return %0 : vector<[8]xi64>
  }
}

// -----
module {
  func.func @test_subui_extended(%arg0: i64, %arg1: i64) -> i64 {
    %0 = arith.subi %arg0, %arg1 : i64
    return %0 : i64
  }
}

// -----
module {
  func.func @test_subui_extended_tensor(%arg0: tensor<8x8xi64>, %arg1: tensor<8x8xi64>) -> tensor<8x8xi64> {
    %0 = arith.subi %arg0, %arg1 : tensor<8x8xi64>
    return %0 : tensor<8x8xi64>
  }
}

// -----
module {
  func.func @test_subui_extended_vector(%arg0: vector<8xi64>, %arg1: vector<8xi64>) -> vector<8xi64> {
    %0 = arith.subi %arg0, %arg1 : vector<8xi64>
    return %0 : vector<8xi64>
  }
}

// -----
module {
  func.func @test_subui_extended_scalable_vector(%arg0: vector<[8]xi64>, %arg1: vector<[8]xi64>) -> vector<[8]xi64> {
    %0 = arith.subi %arg0, %arg1 : vector<[8]xi64>
    return %0 : vector<[8]xi64>
  }
}

// -----
// the same
// -----
// the same
// -----
// the same
// -----
// the same
// -----
// the same
// -----
// the same
// -----
// the same
// -----
// the same
// -----
// the same
// -----
// the same
// -----
module {
  func.func @test_mulsi_extended_vector(%arg0: vector<8xi64>, %arg1: vector<8xi64>) -> vector<8xi64> {
    %0 = arith.muli %arg0, %arg1 : vector<8xi64>
    return %0 : vector<8xi64>
  }
}

// -----
// the same
// -----
// the same
// -----
// the same
// -----
module {
  func.func @test_mului_extended_vector(%arg0: vector<8xi64>, %arg1: vector<8xi64>) -> vector<8xi64> {
    %0 = arith.muli %arg0, %arg1 : vector<8xi64>
    return %0 : vector<8xi64>
  }
}

// -----
// the same
// -----
// the same
// -----
// the same
// -----
// the same
// -----
// the same
// -----
// the same
// -----
// the same
// -----
// the same
// -----
// the same
// -----
// the same
// -----
// the same
// -----
// the same
// -----
// the same
// -----
// the same
// -----
// the same
// -----
// the same
// -----
// the same
// -----
// the same
// -----
// the same
// -----
// the same
// -----
// the same
// -----
// the same
// -----
// the same
// -----
// the same
// -----
// the same
// -----
// the same
// -----
// the same
// -----
// the same
// -----
// the same
// -----
// the same
// -----
// the same
// -----
// the same
// -----
// the same
// -----
// the same
// -----
// the same
// -----
// the same
// -----
// the same
// -----
// the same
// -----
// the same
// -----
// the same
// -----
// the same
// -----
// the same
// -----
// the same
// -----
// the same
// -----
// the same
// -----
// the same
// -----
// the same
// -----
// the same
// -----
// the same
// -----
// the same
// -----
// the same
// -----
// the same
// -----
// the same
// -----
// the same
// -----
// the same
// -----
// the same
// -----
// the same
// -----
// the same
// -----
// the same
// -----
// the same
// -----
// the same
// -----
// the same
// -----
// the same
// -----
// the same
// -----
// the same
// -----
// the same
// -----
// the same
// -----
// the same
// -----
// the same
// -----
// the same
// -----
// the same
// -----
// the same
// -----
// the same
// -----
// the same
// -----
// the same
// -----
// the same
// -----
// the same
// -----
// the same
// -----
// the same
// -----
// the same
// -----
// the same
// -----
// the same
// -----
// the same
// -----
// the same
// -----
// the same
// -----
// the same
// -----
// the same
// -----
// the same
// -----
// the same
// -----
// the same
// -----
// the same
// -----
// the same
// -----
// the same
// -----
// the same
// -----
// the same
// -----
// the same
// -----
// the same
// -----
// the same
// -----
// the same
// -----
// the same
// -----
// the same
// -----
// the same
// -----
// the same
// -----
// the same
// -----
// the same
// -----
// the same
// -----
// the same
// -----
// the same
// -----
// the same
// -----
// the same
// -----
// the same
// -----
// the same
// -----
// the same
// -----
// the same
// -----
// the same
// -----
// the same
// -----
// the same
// -----
// the same
// -----
// the same
// -----
// the same
// -----
// the same
// -----
// the same
// -----
// the same
// -----
// the same
// -----
// the same
// -----
// the same
// -----
// the same
// -----
// the same
// -----
// the same
// -----
// the same
// -----
// the same
// -----
// the same
// -----
// the same
// -----
// the same
// -----
// the same
// -----
// the same
// -----
// the same
// -----
// the same
// -----
// the same
// -----
// the same
// -----
// the same
// -----
// the same
// -----
// the same
// -----
// the same
// -----
// the same
// -----
// the same
// -----
// the same
// -----
// the same
// -----
// the same
// -----
// the same
// -----
// the same
// -----
// the same
// -----
// the same
// -----
// the same
// -----
// the same
// -----
// the same
// -----
// the same
// -----
// the same
// -----
// the same
// -----
// the same
// -----
// the same
// -----
// the same
// -----
// the same
// -----
// the same
// -----
// the same
// -----
// the same
// -----
// the same
// -----
// the same
// -----
// the same
// -----
module {
  func.func @test_constant() {
    return
  }
}

// -----
module {
  func.func @maximum(%arg0: vector<4xf32>, %arg1: vector<4xf32>, %arg2: vector<[4]xf32>, %arg3: vector<[4]xf32>, %arg4: f32, %arg5: f32, %arg6: i32, %arg7: i32) {
    return
  }
}

// -----
module {
  func.func @minimum(%arg0: vector<4xf32>, %arg1: vector<4xf32>, %arg2: vector<[4]xf32>, %arg3: vector<[4]xf32>, %arg4: f32, %arg5: f32, %arg6: i32, %arg7: i32) {
    return
  }
}

// -----
module {
  func.func @fastmath(%arg0: f32, %arg1: f32, %arg2: i32) {
    return
  }
}

// -----
module {
  func.func @roundingmode(%arg0: f32, %arg1: f32) {
    return
  }
}

// -----
// the same
// -----
// the same
// -----
module {
  func.func @intflags_func(%arg0: i64, %arg1: i64) {
    return
  }
}

