module {
  func.func @fail_to_convert_illegal_op_in_region() {
    "test.region_builder"() : () -> ()
    return
  }
}

// -----
module {
  func.func @fail_to_convert_region() {
    "test.region"() ({
    ^bb0(%arg0: i64):
      "test.region_builder"() : () -> ()
      "test.valid"() : () -> ()
    }) : () -> ()
    return
  }
}

// -----
module {
  func.func @create_illegal_block() {
    "test.create_illegal_block"() : () -> ()
    return
  }
}

// -----
module {
  func.func @undo_block_arg_replace() {
    "test.legal_op"() ({
    ^bb0(%arg0: i32, %arg1: i16):
      "test.value_replace"(%arg0, %arg1) {trigger_rollback} : (i32, i16) -> ()
      "test.return"(%arg0) : (i32) -> ()
    }) : () -> ()
    return
  }
}

// -----
module {
  func.func @undo_block_erase() {
    "test.undo_block_erase"() ({
      "unregistered.return"()[^bb1] : () -> ()
    ^bb1:  // pred: ^bb0
      "unregistered.return"() : () -> ()
    }) : () -> ()
  }
}

// -----
module {
  func.func @undo_child_created_before_parent() {
    "test.illegal_op_with_region_anchor"() : () -> ()
    return
  }
}

// -----
module {
  func.func @create_unregistered_op_in_pattern() -> i32 {
    %0 = "test.illegal_op_g"() : () -> i32
    "test.return"(%0) : (i32) -> ()
  }
}

// -----
module {
  func.func @test_move_op_before_rollback() {
    "test.one_region_op"() ({
      %0 = "test.hoist_me"() : () -> i32
      "test.valid"(%0) : (i32) -> ()
    }) : () -> ()
    "test.return"() : () -> ()
  }
}

// -----
module {
  func.func @test_undo_block_move_detached() {
    "test.undo_detached_block_move"() ({
    ^bb0(%arg0: i64):
      "test.return"() : () -> ()
    }) : () -> ()
    "test.return"() : () -> ()
  }
}

// -----
module {
  func.func @test_undo_region_clone() {
    "test.region"() ({
    ^bb0(%arg0: i64):
      "test.invalid"(%arg0) : (i64) -> ()
    }) {legalizer.should_clone} : () -> ()
    %0 = "test.illegal_op_f"() : () -> i32
    "test.return"() : () -> ()
  }
}

// -----
module {
  func.func @test_failed_preorder_legalization() {
    "test.post_order_legalization"() ({
      %0 = "test.illegal_op_g"() : () -> i32
      "test.return"(%0) : (i32) -> ()
    }) : () -> ()
    return
  }
}

