module {
  func.func @simple(%arg0: i32) -> i32 {
    %true = arith.constant true
    %0 = scf.if %true -> (i32) {
      %c1_i32 = arith.constant 1 : i32
      scf.yield %c1_i32 : i32
    } else {
      scf.yield %arg0 : i32
    }
    return %0 : i32
  }
}

// -----
module {
  func.func @simple_both_same(%arg0: i1) -> i32 {
    %0 = scf.if %arg0 -> (i32) {
      %c1_i32 = arith.constant 1 : i32
      scf.yield %c1_i32 : i32
    } else {
      %c1_i32 = arith.constant 1 : i32
      scf.yield %c1_i32 : i32
    }
    return %0 : i32
  }
}

// -----
module {
  func.func @overdefined_unknown_condition(%arg0: i1, %arg1: i32) -> i32 {
    %0 = scf.if %arg0 -> (i32) {
      %c1_i32 = arith.constant 1 : i32
      scf.yield %c1_i32 : i32
    } else {
      scf.yield %arg1 : i32
    }
    return %0 : i32
  }
}

// -----
module {
  func.func @overdefined_different_constants(%arg0: i1) -> i32 {
    %0 = scf.if %arg0 -> (i32) {
      %c1_i32 = arith.constant 1 : i32
      scf.yield %c1_i32 : i32
    } else {
      %c2_i32 = arith.constant 2 : i32
      scf.yield %c2_i32 : i32
    }
    return %0 : i32
  }
}

// -----
module {
  func.func @simple_loop(%arg0: index, %arg1: index, %arg2: index) -> i32 {
    %c0_i32 = arith.constant 0 : i32
    %0 = scf.for %arg3 = %arg0 to %arg1 step %arg2 iter_args(%arg4 = %c0_i32) -> (i32) {
      %1 = arith.addi %arg4, %arg4 : i32
      scf.yield %1 : i32
    }
    return %0 : i32
  }
}

// -----
module {
  func.func @loop_overdefined(%arg0: index, %arg1: index, %arg2: index) -> i32 {
    %c1_i32 = arith.constant 1 : i32
    %0 = scf.for %arg3 = %arg0 to %arg1 step %arg2 iter_args(%arg4 = %c1_i32) -> (i32) {
      %1 = arith.addi %arg4, %arg4 : i32
      scf.yield %1 : i32
    }
    return %0 : i32
  }
}

// -----
module {
  func.func @loop_inner_control_flow(%arg0: index, %arg1: index, %arg2: index) -> i32 {
    %c1_i32 = arith.constant 1 : i32
    %0 = scf.for %arg3 = %arg0 to %arg1 step %arg2 iter_args(%arg4 = %c1_i32) -> (i32) {
      %c20_i32 = arith.constant 20 : i32
      %1 = arith.cmpi ult, %arg4, %c20_i32 : i32
      %2 = scf.if %1 -> (i32) {
        %c1_i32_0 = arith.constant 1 : i32
        scf.yield %c1_i32_0 : i32
      } else {
        %3 = arith.addi %arg4, %c1_i32 : i32
        scf.yield %3 : i32
      }
      scf.yield %2 : i32
    }
    return %0 : i32
  }
}

// -----
module {
  func.func @loop_region_branch_terminator_op(%arg0: i32) {
    %c2_i32 = arith.constant 2 : i32
    %0 = scf.while (%arg1 = %c2_i32) : (i32) -> i32 {
      %1 = arith.cmpi sgt, %arg0, %arg1 : i32
      scf.condition(%1) %arg1 : i32
    } do {
    ^bb0(%arg1: i32):
      scf.yield %arg1 : i32
    }
    return
  }
}

// -----
module {
  func.func @while_loop_different_arg_count() -> index {
    %c0 = arith.constant 0 : index
    %c1 = arith.constant 1 : index
    %0 = scf.while (%arg0 = %c0, %arg1 = %c1) : (index, index) -> index {
      %1 = arith.cmpi slt, %arg0, %c1 : index
      scf.condition(%1) %arg1 : index
    } do {
    ^bb0(%arg0: index):
      %1 = arith.muli %arg0, %c1 : index
      scf.yield %c0, %1 : index, index
    }
    return %0 : index
  }
}

// -----
module {
  func.func @while_loop_false_condition(%arg0: index) -> index {
    %c0 = arith.constant 0 : index
    %c1 = arith.constant 1 : index
    %0 = arith.muli %arg0, %c0 : index
    %1 = scf.while (%arg1 = %0) : (index) -> index {
      %2 = arith.cmpi slt, %arg1, %c0 : index
      scf.condition(%2) %arg1 : index
    } do {
    ^bb0(%arg1: index):
      %2 = arith.addi %arg1, %c1 : index
      scf.yield %2 : index
    }
    return %1 : index
  }
}

