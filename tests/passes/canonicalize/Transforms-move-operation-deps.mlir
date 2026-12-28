// the same
// -----
// the same
// -----
// the same
// -----
module {
  func.func @move_region_dependencies(%arg0: f32) -> f32 {
    %0 = "before"() : () -> f32
    %1 = arith.addf %arg0, %arg0 {moved_op_1} : f32
    %2 = arith.mulf %1, %1 : f32
    %3 = "foo"() ({
      "yield"(%2) : (f32) -> ()
    }) : () -> f32
    return %3 : f32
  }
}

// -----
module {
  func.func @ignore_basic_block_arguments() -> f32 {
    %0 = "test"() : () -> f32
    return %0 : f32
  }
}

// -----
module {
  func.func @do_not_move_slice() -> f32 {
    %cst = arith.constant 2.000000e+00 : f32
    %0 = "foo"(%cst) : (f32) -> f32
    return %0 : f32
  }
}

// -----
module {
  func.func @do_not_move_slice_region() -> f32 {
    %cst = arith.constant 2.000000e+00 : f32
    %0 = "foo"() ({
      "yield"(%cst) : (f32) -> ()
    }) : () -> f32
    return %0 : f32
  }
}

// -----
// the same
// -----
module {
  func.func @simple_move_values(%arg0: index) -> index {
    %0 = "before"() : () -> index
    %1 = "foo"(%arg0, %arg0) : (index, index) -> index
    return %1 : index
  }
}

// -----
// the same
// -----
module {
  func.func @move_values_in_topological_sort_order(%arg0: index, %arg1: index) -> index {
    %c0 = arith.constant 0 : index
    %0 = "before"() : () -> index
    %1 = arith.addi %arg0, %arg0 {moved_op_1} : index
    %2 = arith.muli %1, %1 {moved_op_3} : index
    %3 = arith.andi %1, %2 {moved_op_4} : index
    %4 = "foo"(%3, %c0) : (index, index) -> index
    return %4 : index
  }
}

// -----
// the same
// -----
module {
  func.func @move_only_required_defns_2(%arg0: index) -> (index, index, index, index) {
    %c0 = arith.constant 0 : index
    %0 = "unmoved_op"() : () -> index
    %1 = "dummy_op"() : () -> index
    %2 = "before"() : () -> index
    return %0, %1, %2, %c0 : index, index, index, index
  }
}

// -----
module {
  func.func @move_with_block_arguments() -> (index, index) {
    %0 = "unmoved_op"() : () -> index
    %1 = "before"() : () -> index
    %2 = arith.addi %0, %0 {moved_op} : index
    return %1, %2 : index, index
  }
}

// -----
// the same
// -----
// the same
// -----
module {
  func.func @move_op_using_outer_loop_iv(%arg0: index, %arg1: index, %arg2: index) -> index {
    scf.for %arg3 = %arg0 to %arg1 step %arg2 {
      %0 = "before"() : () -> index
      scf.for %arg4 = %arg0 to %arg1 step %arg2 {
        %1 = arith.addi %arg3, %arg3 {to_move} : index
        "use"(%1) : (index) -> ()
      }
    }
    return %arg0 : index
  }
}

// -----
module {
  func.func @move_out_of_doubly_nested_region(%arg0: index, %arg1: i1, %arg2: i1) -> index {
    %0 = "before"() : () -> index
    %1 = arith.andi %arg1, %arg2 : i1
    %2 = scf.if %1 -> (index) {
      %3 = arith.addi %arg0, %arg0 {to_move} : index
      scf.yield %3 : index
    } else {
      scf.yield %arg0 : index
    }
    return %2 : index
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
  func.func @captured_block_arg_does_not_dominate(%arg0: f32, %arg1: i1) -> f32 {
    %0 = arith.addf %arg0, %arg0 {before} : f32
    %1 = scf.if %arg1 -> (f32) {
      %3 = arith.addf %0, %0 : f32
      scf.yield %3 : f32
    } else {
      scf.yield %0 : f32
    }
    %2 = arith.mulf %1, %1 {target} : f32
    return %2 : f32
  }
}

