module {
  func.func @acceptable_ir_has_cleanable_loop_of_conditional_and_branch_op(%arg0: i1) {
    %c0_i32 = arith.constant 0 : i32
    cf.br ^bb1(%c0_i32 : i32)
  ^bb1(%0: i32):  // 2 preds: ^bb0, ^bb2
    %c1_i32 = arith.constant 1 : i32
    cf.br ^bb2(%0, %c1_i32 : i32, i32)
  ^bb2(%1: i32, %2: i32):  // pred: ^bb1
    cf.cond_br %arg0, ^bb1(%1 : i32), ^bb3(%1 : i32)
  ^bb3(%3: i32):  // pred: ^bb2
    return
  }
}

// -----
module {
  func.func @cleanable_loop_iter_args_value(%arg0: index) -> index {
    %c0 = arith.constant 0 : index
    %c1 = arith.constant 1 : index
    %c10 = arith.constant 10 : index
    %c0_0 = arith.constant 0 : index
    %0:2 = scf.for %arg1 = %c0 to %c10 step %c1 iter_args(%arg2 = %arg0, %arg3 = %c0_0) -> (index, index) {
      %1 = arith.addi %arg2, %arg1 : index
      scf.yield %1, %arg3 : index, index
    }
    return %0#0 : index
  }
}

// -----
module {
  func.func @clean_region_branch_op_dont_remove_first_2_results_but_remove_first_operand(%arg0: i1, %arg1: i32, %arg2: i32) -> i32 {
    %0:3 = scf.while (%arg3 = %arg1, %arg4 = %arg2) : (i32, i32) -> (i32, i32, i32) {
      %1 = arith.addi %arg4, %arg4 : i32
      %2 = arith.addi %arg3, %arg3 : i32
      scf.condition(%arg0) %1, %arg4, %2 : i32, i32, i32
    } do {
    ^bb0(%arg3: i32, %arg4: i32, %arg5: i32):
      %1 = arith.addi %arg4, %arg4 : i32
      scf.yield %arg5, %1 : i32, i32
    }
    return %0#0 : i32
  }
}

// -----
module {
  func.func @dead_value_loop_ivs_has_result(%arg0: index, %arg1: index, %arg2: index, %arg3: i1) -> i1 {
    %0 = scf.for %arg4 = %arg0 to %arg1 step %arg2 iter_args(%arg5 = %arg3) -> (i1) {
      cf.assert %arg3, "loop not dead"
      scf.yield %arg3 : i1
    }
    return %0 : i1
  }
}

// -----
module {
  func.func @op_block_have_dead_arg(%arg0: index, %arg1: index, %arg2: i1) {
    scf.execute_region {
      cf.cond_br %arg2, ^bb1(%arg0 : index), ^bb1(%arg1 : index)
    ^bb1(%0: index):  // 2 preds: ^bb0, ^bb0
      scf.yield
    }
    return
  }
}

// -----
module {
  func.func @replace_dead_operation_results_with_poison(%arg0: vector<1xindex>) -> vector<1xindex> {
    %0 = scf.while (%arg1 = %arg0) : (vector<1xindex>) -> vector<1xindex> {
      %true = arith.constant true
      scf.condition(%true) %arg1 : vector<1xindex>
    } do {
    ^bb0(%arg1: vector<1xindex>):
      scf.yield %arg1 : vector<1xindex>
    }
    %1 = scf.while (%arg1 = %0) : (vector<1xindex>) -> vector<1xindex> {
      %2:3 = "test.three"(%0) : (vector<1xindex>) -> (i1, i32, vector<1xindex>)
      scf.condition(%2#0) %2#2 : vector<1xindex>
    } do {
    ^bb0(%arg1: vector<1xindex>):
      scf.yield %arg1 : vector<1xindex>
    }
    return %1 : vector<1xindex>
  }
}

