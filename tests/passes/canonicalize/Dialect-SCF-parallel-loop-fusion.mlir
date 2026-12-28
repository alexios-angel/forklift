module {
  func.func @fuse_empty_loops() {
    return
  }
}

// -----
module {
  func.func @fuse_ops_between(%arg0: f32, %arg1: f32) -> f32 {
    %0 = arith.addf %arg0, %arg1 : f32
    return %0 : f32
  }
}

// -----
module {
  func.func @do_not_fuse_nested_ploop1() {
    return
  }
}

// -----
module {
  func.func @do_not_fuse_nested_ploop2() {
    return
  }
}

// -----
module {
  func.func @do_not_fuse_loops_unmatching_num_loops() {
    return
  }
}

// -----
module {
  func.func @do_not_fuse_loops_unmatching_iteration_space() {
    return
  }
}

