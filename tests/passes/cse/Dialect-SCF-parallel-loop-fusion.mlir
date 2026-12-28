module {
  func.func @fuse_empty_loops() {
    %c2 = arith.constant 2 : index
    %c0 = arith.constant 0 : index
    %c1 = arith.constant 1 : index
    return
  }
}

// -----
module {
  func.func @fuse_ops_between(%arg0: f32, %arg1: f32) -> f32 {
    %c2 = arith.constant 2 : index
    %c0 = arith.constant 0 : index
    %c1 = arith.constant 1 : index
    %0 = arith.addf %arg0, %arg1 : f32
    return %0 : f32
  }
}

// -----
module {
  func.func @do_not_fuse_nested_ploop1() {
    %c2 = arith.constant 2 : index
    %c0 = arith.constant 0 : index
    %c1 = arith.constant 1 : index
    return
  }
}

// -----
module {
  func.func @do_not_fuse_nested_ploop2() {
    %c2 = arith.constant 2 : index
    %c0 = arith.constant 0 : index
    %c1 = arith.constant 1 : index
    return
  }
}

// -----
module {
  func.func @do_not_fuse_loops_unmatching_num_loops() {
    %c2 = arith.constant 2 : index
    %c0 = arith.constant 0 : index
    %c1 = arith.constant 1 : index
    return
  }
}

// -----
module {
  func.func @do_not_fuse_loops_unmatching_iteration_space() {
    %c0 = arith.constant 0 : index
    %c1 = arith.constant 1 : index
    %c2 = arith.constant 2 : index
    %c4 = arith.constant 4 : index
    return
  }
}

