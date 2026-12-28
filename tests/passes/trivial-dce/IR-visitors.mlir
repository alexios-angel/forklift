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
module {
  func.func @unstructured_cfg() {
    "test.region.op0"() ({
      "test.op0"() : () -> ()
      cf.br ^bb1
    ^bb1:  // pred: ^bb0
      "test.op2"() : () -> ()
    }) : () -> ()
    return
  }
}

// -----
module {
  func.func @unordered_cfg_with_loop() {
    "test.region.op0"() ({
      %0 = "test.op0"() : () -> i1
      cf.cond_br %0, ^bb2, ^bb3
    ^bb1:  // pred: ^bb2
      "test.op1"(%1) : (i32) -> ()
      cf.br ^bb4
    ^bb2:  // 2 preds: ^bb0, ^bb3
      %1 = "test.op2"() : () -> i32
      cf.br ^bb1
    ^bb3:  // pred: ^bb0
      "test.op3"() : () -> ()
      cf.br ^bb2
    ^bb4:  // pred: ^bb1
      "test.op5"() : () -> ()
      cf.br ^bb5
    ^bb5:  // pred: ^bb4
      "test.op7"() : () -> ()
    }) : () -> ()
    return
  }
}

// -----
module {
  func.func @test_no_skip_block_erasure() {
    cf.br ^bb1
  ^bb1:  // pred: ^bb0
    cf.br ^bb2
  ^bb2:  // pred: ^bb1
    return
  }
}

// -----
// the same
