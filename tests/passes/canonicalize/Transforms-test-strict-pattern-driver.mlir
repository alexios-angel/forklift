module {
  func.func @test_erase() {
    %0 = "test.arg0"() : () -> i32
    %1 = "test.arg1"() : () -> i32
    %2 = "test.erase_op"(%0, %1) : (i32, i32) -> i32
    return
  }
}

// -----
module {
  func.func @test_insert_same_op() {
    %0 = "test.insert_same_op"() : () -> i32
    return
  }
}

// -----
module {
  func.func @test_replace_with_new_op() {
    %0 = "test.replace_with_new_op"() : () -> i32
    %1 = "test.dummy_user"(%0) : (i32) -> i32
    %2 = "test.dummy_user"(%0) : (i32) -> i32
    return
  }
}

// -----
module {
  func.func @test_replace_with_erase_op() {
    "test.replace_with_new_op"() {create_erase_op} : () -> ()
    return
  }
}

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
module {
  func.func @test_remove_diamond(%arg0: i1) {
    "test.erase_op"() ({
      cf.cond_br %arg0, ^bb1, ^bb2
    ^bb1:  // pred: ^bb0
      "test.foo"() : () -> ()
      cf.br ^bb3
    ^bb2:  // pred: ^bb0
      "test.bar"() : () -> ()
      cf.br ^bb3
    ^bb3:  // 2 preds: ^bb1, ^bb2
      "test.qux"() : () -> ()
    }) : () -> ()
    return
  }
}

// -----
module {
  func.func @test_move_op_before() {
    "test.op_with_region"() ({
      "test.move_before_parent_op"() : () -> ()
      "test.dummy_terminator"() : () -> ()
    }) : () -> ()
    return
  }
}

// -----
module {
  func.func @test_inline_block_before() {
    "test.inline_blocks_into_parent"() ({
      "test.op_1"() : () -> ()
      "test.op_2"() : () -> ()
      "test.op_3"() : () -> ()
    }) : () -> ()
    return
  }
}

// -----
module {
  func.func @test_split_block() {
    "test.op_with_region"() ({
      "test.op_1"() : () -> ()
      "test.split_block_here"() : () -> ()
      "test.op_2"() : () -> ()
      "test.op_3"() : () -> ()
    }) : () -> ()
    return
  }
}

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

