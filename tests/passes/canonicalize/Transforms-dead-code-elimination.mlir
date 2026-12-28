module {
  func.func @simple_test(%arg0: i16) -> i16 {
    %c5_i16 = arith.constant 5 : i16
    %0 = arith.addi %arg0, %c5_i16 : i16
    return %0 : i16
  }
}

// -----
module {
  func.func @eliminate_from_region(%arg0: index, %arg1: index, %arg2: index) {
    %c5_i16 = arith.constant 5 : i16
    scf.for %arg3 = %arg0 to %arg1 step %arg2 {
      "test.print"(%c5_i16) : (i16) -> ()
    }
    return
  }
}

// -----
module {
  func.func @eliminate_op_with_region(%arg0: index, %arg1: index, %arg2: index) {
    return
  }
}

// -----
module {
  func.func @unstructured_control_flow(%arg0: i16) -> i16 {
    %c5_i16 = arith.constant 5 : i16
    %0 = arith.addi %arg0, %c5_i16 : i16
    return %0 : i16
  }
}

// -----
module {
  func.func @remove_dead_block() {
    return
  }
}

// -----
module {
  func.func @potentially_side_effecting_op() {
    "test.print"() : () -> ()
    return
  }
}

// -----
module {
  func.func @miss_nested_operand_of_erased_op(%arg0: i16, %arg1: i1) {
    return
  }
}

// -----
module {
  func.func @dead_blocks() {
    return
  }
}

