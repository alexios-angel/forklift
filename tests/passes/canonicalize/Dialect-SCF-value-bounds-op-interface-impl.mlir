// the same
// -----
module {
  func.func @scf_for_index_result_small(%arg0: index, %arg1: index, %arg2: index, %arg3: index) {
    scf.for %arg4 = %arg1 to %arg2 step %arg3 {
      %1 = "test.reify_bound"(%arg0) {type = "EQ"} : (index) -> index
      "test.some_use"(%1) : (index) -> ()
    }
    %0 = "test.reify_bound"(%arg0) {type = "EQ"} : (index) -> index
    "test.some_use"(%0) : (index) -> ()
    return
  }
}

// -----
module {
  func.func @scf_for_index_result(%arg0: index, %arg1: index, %arg2: index, %arg3: index) {
    scf.for %arg4 = %arg1 to %arg2 step %arg3 {
      %1 = "test.reify_bound"(%arg0) {type = "EQ"} : (index) -> index
      "test.some_use"(%1) : (index) -> ()
    }
    %0 = "test.reify_bound"(%arg0) {type = "EQ"} : (index) -> index
    "test.some_use"(%0) : (index) -> ()
    return
  }
}

// -----
module {
  func.func @scf_for_tensor_result_small(%arg0: tensor<?xf32>, %arg1: index, %arg2: index, %arg3: index) {
    scf.for %arg4 = %arg1 to %arg2 step %arg3 {
      %1 = "test.reify_bound"(%arg0) {dim = 0 : i64, type = "EQ"} : (tensor<?xf32>) -> index
      "test.some_use"(%1) : (index) -> ()
    }
    %0 = "test.reify_bound"(%arg0) {dim = 0 : i64, type = "EQ"} : (tensor<?xf32>) -> index
    "test.some_use"(%0) : (index) -> ()
    return
  }
}

// -----
// the same
// -----
module {
  func.func @scf_if_constant(%arg0: i1) {
    %c4 = arith.constant 4 : index
    %c9 = arith.constant 9 : index
    %0 = arith.select %arg0, %c4, %c9 : index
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
  func.func @scf_if_no_affine_bound(%arg0: index, %arg1: index, %arg2: i1) {
    %0 = arith.select %arg2, %arg0, %arg1 : index
    %1 = "test.reify_bound"(%0) {type = "LB"} : (index) -> index
    "test.some_use"(%1) : (index) -> ()
    return
  }
}

// -----
module {
  func.func @scf_if_eq(%arg0: index, %arg1: index, %arg2: i1) {
    %0 = scf.if %arg2 -> (index) {
      %2 = arith.addi %arg0, %arg1 : index
      scf.yield %2 : index
    } else {
      %2 = arith.addi %arg1, %arg0 : index
      scf.yield %2 : index
    }
    %1 = "test.reify_bound"(%0) {type = "EQ"} : (index) -> index
    "test.some_use"(%1) : (index) -> ()
    return
  }
}

// -----
// the same
// -----
module {
  func.func @scf_for_induction_var_upper_bound() {
    %c0 = arith.constant 0 : index
    %c2 = arith.constant 2 : index
    %c3 = arith.constant 3 : index
    %c4 = arith.constant 4 : index
    %c5 = arith.constant 5 : index
    %c8 = arith.constant 8 : index
    %c10 = arith.constant 10 : index
    scf.for %arg0 = %c0 to %c10 step %c4 {
      "test.compare"(%arg0, %c8) {cmp = "LE"} : (index, index) -> ()
    }
    scf.for %arg0 = %c2 to %c8 step %c3 {
      "test.compare"(%arg0, %c5) {cmp = "LE"} : (index, index) -> ()
    }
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
