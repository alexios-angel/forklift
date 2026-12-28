module {
  func.func @structured_cfg() {
    %c1 = arith.constant 1 : index
    %c10 = arith.constant 10 : index
    scf.for %arg0 = %c1 to %c10 step %c1 {
      %0 = "test.zero"(%arg0) : (index) -> i1
      scf.if %0 {
        "test.one"(%arg0) : (index) -> ()
      } else {
        "test.two"(%arg0) : (index) -> ()
      }
      "test.three"(%arg0) : (index) -> ()
    } {walk_blocks, walk_regions}
    return
  }
}

// -----
// the same
// -----
// the same
// -----
module {
  func.func @test_no_skip_block_erasure() {
    %c0 = arith.constant 0 : index
    %c3 = arith.constant 3 : index
    cf.br ^bb1
  ^bb1:  // pred: ^bb0
    cf.br ^bb2
  ^bb2:  // pred: ^bb1
    return
  }
}

// -----
// the same
