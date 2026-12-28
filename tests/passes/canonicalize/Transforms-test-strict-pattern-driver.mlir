// the same
// -----
// the same
// -----
// the same
// -----
// the same
// -----
module {
  func.func @test_trigger_rewrite_through_block() {
    return
  }
}

// -----
module {
  func.func @test_remove_cyclic_blocks() {
    "test.erase_op"() ({
      %0 = "test.dummy_op"() : () -> i1
      cf.br ^bb1
    ^bb1:  // 2 preds: ^bb0, ^bb1
      "test.foo"(%0) : (i1) -> ()
      "test.bar"(%0) : (i1) -> ()
      cf.br ^bb1
    }) : () -> ()
    return
  }
}

// -----
module {
  func.func @test_remove_dead_blocks() {
    "test.erase_op"() ({
      %0 = "test.dummy_op"() : () -> i1
    }) : () -> ()
    return
  }
}

// -----
module {
  func.func @test_remove_nested_ops() {
    "test.erase_op"() ({
      %0 = "test.dummy_op"() : () -> i1
      cf.br ^bb1
    ^bb1:  // 2 preds: ^bb0, ^bb1
      "test.foo"() ({
        "test.nested_a"() : () -> ()
        "test.nested_b"() : () -> ()
      }) : () -> ()
      "test.bar"(%0) : (i1) -> ()
      cf.br ^bb1
    }) : () -> ()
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
  func.func @clone_op() {
    "test.clone_me"() ({
      "test.foo"() : () -> ()
    }) : () -> ()
    return
  }
}

// -----
module {
  func.func @test_clone_region_before() {
    "test.clone_region_before"() ({
      "test.op_1"() : () -> ()
    }) : () -> ()
    return
  }
}

