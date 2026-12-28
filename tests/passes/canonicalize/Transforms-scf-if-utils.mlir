module {
  func.func @outline_if_else(%arg0: i1, %arg1: index, %arg2: memref<?xf32>, %arg3: i8) {
    %true = arith.constant true
    scf.if %arg0 {
      %0 = "some_op"(%true, %arg2) : (i1, memref<?xf32>) -> i8
    }
    return
  }
}

// -----
module {
  func.func @outline_if(%arg0: i1, %arg1: index, %arg2: memref<?xf32>, %arg3: i8) {
    %true = arith.constant true
    scf.if %arg0 {
      "some_op"(%true, %arg2) : (i1, memref<?xf32>) -> ()
    }
    return
  }
}

// -----
module {
  func.func @outline_empty_if_else(%arg0: i1, %arg1: index, %arg2: memref<?xf32>, %arg3: i8) {
    %false = arith.constant false
    scf.if %arg0 {
    } else {
      "some_op"(%false, %arg2) : (i1, memref<?xf32>) -> ()
    }
    return
  }
}

