module {
  func.func @acceptable_ir_has_cleanable_loop_of_conditional_and_branch_op(%arg0: i1) {
    cf.br ^bb1
  ^bb1:  // 2 preds: ^bb0, ^bb1
    cf.cond_br %arg0, ^bb1, ^bb2
  ^bb2:  // pred: ^bb1
    return
  }
}

// -----
module {
  func.func @cleanable_loop_iter_args_value(%arg0: index) -> index {
    %c0 = arith.constant 0 : index
    %c1 = arith.constant 1 : index
    %c10 = arith.constant 10 : index
    %0 = scf.for %arg1 = %c0 to %c10 step %c1 iter_args(%arg2 = %arg0) -> (index) {
      %1 = arith.addi %arg2, %arg1 : index
      scf.yield %1 : index
    }
    return %0 : index
  }
}

// -----
// the same
// -----
module {
  func.func @dead_value_loop_ivs_has_result(%arg0: index, %arg1: index, %arg2: index, %arg3: i1) -> i1 {
    scf.for %arg4 = %arg0 to %arg1 step %arg2 {
      cf.assert %arg3, "loop not dead"
    }
    return %arg3 : i1
  }
}

// -----
module {
  func.func @op_block_have_dead_arg(%arg0: index, %arg1: index, %arg2: i1) {
    return
  }
}

// -----
module {
  func.func @replace_dead_operation_results_with_poison(%arg0: vector<1xindex>) -> vector<1xindex> {
    %0 = scf.while : () -> vector<1xindex> {
      %1:3 = "test.three"(%arg0) : (vector<1xindex>) -> (i1, i32, vector<1xindex>)
      scf.condition(%1#0) %1#2 : vector<1xindex>
    } do {
    ^bb0(%arg1: vector<1xindex>):
      scf.yield
    }
    return %0 : vector<1xindex>
  }
}

