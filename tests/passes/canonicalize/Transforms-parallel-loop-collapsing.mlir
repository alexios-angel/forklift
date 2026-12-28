module {
  func.func @parallel_many_dims() {
    %c0 = arith.constant 0 : index
    %c1 = arith.constant 1 : index
    %c2 = arith.constant 2 : index
    %c3 = arith.constant 3 : index
    %c6 = arith.constant 6 : index
    %c9 = arith.constant 9 : index
    %c10 = arith.constant 10 : index
    %c12 = arith.constant 12 : index
    %c26 = arith.constant 26 : index
    scf.parallel (%arg0, %arg1) = (%c0, %c9) to (%c2, %c26) step (%c1, %c10) {
      %0 = "magic.op"(%arg0, %c3, %c6, %arg1, %c12) : (index, index, index, index, index) -> index
      scf.reduce 
    }
    return
  }
}

