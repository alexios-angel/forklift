module {
  func.func @if_no_else(%arg0: i1, %arg1: index, %arg2: memref<?xf32>, %arg3: i8) {
    %true = arith.constant true
    scf.if %arg0 {
      "some_op"(%true, %arg2) : (i1, memref<?xf32>) -> ()
    }
    return
  }
}

