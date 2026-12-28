module {
  func.func @simple_constant() -> (i32, i32) {
    %c1_i32 = arith.constant 1 : i32
    return %c1_i32, %c1_i32 : i32, i32
  }
}

// -----
module {
  func.func @many(%arg0: f32, %arg1: f32) -> f32 {
    %0 = arith.addf %arg0, %arg1 : f32
    %1 = arith.addf %0, %0 : f32
    %2 = arith.addf %1, %1 : f32
    %3 = arith.addf %2, %2 : f32
    return %3 : f32
  }
}

// -----
// the same
// -----
module {
  func.func @different_attributes(%arg0: index, %arg1: index) -> (i1, i1, i1) {
    %0 = arith.cmpi slt, %arg0, %arg1 : index
    %1 = arith.cmpi ne, %arg0, %arg1 : index
    return %0, %1, %1 : i1, i1, i1
  }
}

// -----
module {
  func.func @down_propagate() -> i32 {
    %c1_i32 = arith.constant 1 : i32
    %true = arith.constant true
    cf.cond_br %true, ^bb1, ^bb2(%c1_i32 : i32)
  ^bb1:  // pred: ^bb0
    cf.br ^bb2(%c1_i32 : i32)
  ^bb2(%0: i32):  // 2 preds: ^bb0, ^bb1
    return %0 : i32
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
