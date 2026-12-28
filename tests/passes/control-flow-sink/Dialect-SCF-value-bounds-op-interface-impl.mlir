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
  func.func @scf_if_constant(%arg0: i1) {
    %0 = scf.if %arg0 -> (index) {
      %c4 = arith.constant 4 : index
      scf.yield %c4 : index
    } else {
      %c9 = arith.constant 9 : index
      scf.yield %c9 : index
    }
    %1 = "test.reify_bound"(%0) {type = "LB"} : (index) -> index
    %2 = "test.reify_bound"(%0) {type = "UB"} : (index) -> index
    "test.some_use"(%1, %2) : (index, index) -> ()
    return
  }
}

// -----
module {
  func.func @scf_if_dynamic(%arg0: index, %arg1: index, %arg2: i1) {
    %0 = scf.if %arg2 -> (index) {
      %3 = arith.addi %arg0, %arg1 : index
      scf.yield %3 : index
    } else {
      %c4 = arith.constant 4 : index
      %3 = arith.addi %arg1, %c4 : index
      %4 = arith.addi %3, %arg0 : index
      scf.yield %4 : index
    }
    %1 = "test.reify_bound"(%0) {type = "LB"} : (index) -> index
    %2 = "test.reify_bound"(%0) {type = "UB"} : (index) -> index
    "test.some_use"(%1, %2) : (index, index) -> ()
    return
  }
}

// -----
// the same
// -----
module {
  func.func @scf_if_eq(%arg0: index, %arg1: index, %arg2: i1) {
    %0 = scf.if %arg2 -> (index) {
      %2 = arith.addi %arg0, %arg1 : index
      scf.yield %2 : index
    } else {
      %c0 = arith.constant 0 : index
      %2 = arith.addi %arg1, %c0 : index
      %3 = arith.addi %2, %arg0 : index
      scf.yield %3 : index
    }
    %1 = "test.reify_bound"(%0) {type = "EQ"} : (index) -> index
    "test.some_use"(%1) : (index) -> ()
    return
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
module {
  func.func @scf_for_result_infer_dynamic_init_big_step(%arg0: index) {
    %c0 = arith.constant 0 : index
    %c2 = arith.constant 2 : index
    %c4 = arith.constant 4 : index
    %c5 = arith.constant 5 : index
    %c10 = arith.constant 10 : index
    %0 = scf.for %arg1 = %c0 to %c10 step %c2 iter_args(%arg2 = %arg0) -> (index) {
      %3 = "test.some_use"() : () -> i1
      %4 = scf.if %3 -> (index) {
        %c1 = arith.constant 1 : index
        %5 = arith.addi %arg2, %c1 : index
        scf.yield %5 : index
      } else {
        scf.yield %arg2 : index
      }
      scf.yield %4 : index
    }
    %1 = arith.addi %arg0, %c5 : index
    %2 = arith.addi %arg0, %c4 : index
    "test.compare"(%0, %1) {cmp = "LE"} : (index, index) -> ()
    "test.compare"(%0, %2) {cmp = "LE"} : (index, index) -> ()
    return
  }
}

// -----
// the same
