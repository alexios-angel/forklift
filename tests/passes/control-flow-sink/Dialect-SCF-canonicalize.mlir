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
module {
  func.func @to_select1(%arg0: i1) -> index {
    %0 = scf.if %arg0 -> (index) {
      %c0 = arith.constant 0 : index
      scf.yield %c0 : index
    } else {
      %c1 = arith.constant 1 : index
      scf.yield %c1 : index
    }
    return %0 : index
  }
}

// -----
module {
  func.func @to_select_same_val(%arg0: i1) -> (index, index) {
    %c1 = arith.constant 1 : index
    %0:2 = scf.if %arg0 -> (index, index) {
      %c0 = arith.constant 0 : index
      scf.yield %c0, %c1 : index, index
    } else {
      scf.yield %c1, %c1 : index, index
    }
    return %0#0, %0#1 : index, index
  }
}

// -----
module {
  func.func @to_select_with_body(%arg0: i1) -> index {
    %0 = scf.if %arg0 -> (index) {
      %c0 = arith.constant 0 : index
      "test.op"() : () -> ()
      scf.yield %c0 : index
    } else {
      %c1 = arith.constant 1 : index
      scf.yield %c1 : index
    }
    return %0 : index
  }
}

// -----
module {
  func.func @to_select2(%arg0: i1) -> (index, index) {
    %0:2 = scf.if %arg0 -> (index, index) {
      %c1 = arith.constant 1 : index
      %c0 = arith.constant 0 : index
      scf.yield %c0, %c1 : index, index
    } else {
      %c3 = arith.constant 3 : index
      %c2 = arith.constant 2 : index
      scf.yield %c2, %c3 : index, index
    }
    return %0#0, %0#1 : index, index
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
module {
  func.func @replace_if_with_cond1(%arg0: i1) -> (i32, i1) {
    %0:2 = scf.if %arg0 -> (i32, i1) {
      %true = arith.constant true
      %1 = "test.get_some_value"() : () -> i32
      scf.yield %1, %true : i32, i1
    } else {
      %false = arith.constant false
      %1 = "test.get_some_value"() : () -> i32
      scf.yield %1, %false : i32, i1
    }
    return %0#0, %0#1 : i32, i1
  }
}

// -----
module {
  func.func @replace_if_with_cond2(%arg0: i1) -> (i32, i1) {
    %0:2 = scf.if %arg0 -> (i32, i1) {
      %false = arith.constant false
      %1 = "test.get_some_value"() : () -> i32
      scf.yield %1, %false : i32, i1
    } else {
      %true = arith.constant true
      %1 = "test.get_some_value"() : () -> i32
      scf.yield %1, %true : i32, i1
    }
    return %0#0, %0#1 : i32, i1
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
