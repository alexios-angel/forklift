"builtin.module"() ({
  "func.func"() <{function_type = () -> (), sym_name = "fail_to_convert_illegal_op_in_region"}> ({
    "test.region_builder"() : () -> ()
    "func.return"() : () -> ()
  }) : () -> ()
}) : () -> ()

// -----
"builtin.module"() ({
  "func.func"() <{function_type = () -> (), sym_name = "fail_to_convert_region"}> ({
    "test.region"() ({
    ^bb0(%arg0: i64):
      "test.region_builder"() : () -> ()
      "test.valid"() : () -> ()
    }) : () -> ()
    "func.return"() : () -> ()
  }) : () -> ()
}) : () -> ()

// -----
"builtin.module"() ({
  "func.func"() <{function_type = () -> (), sym_name = "create_illegal_block"}> ({
    "test.create_illegal_block"() : () -> ()
    "func.return"() : () -> ()
  }) : () -> ()
}) : () -> ()

// -----
"builtin.module"() ({
  "func.func"() <{function_type = () -> (), sym_name = "undo_block_arg_replace"}> ({
    "test.legal_op"() ({
    ^bb0(%arg0: i32, %arg1: i16):
      "test.value_replace"(%arg0, %arg1) {trigger_rollback} : (i32, i16) -> ()
      "test.return"(%arg0) : (i32) -> ()
    }) : () -> ()
    "func.return"() : () -> ()
  }) : () -> ()
}) : () -> ()

// -----
"builtin.module"() ({
  "func.func"() <{function_type = () -> (), sym_name = "undo_block_erase"}> ({
    "test.undo_block_erase"() ({
      "unregistered.return"()[^bb1] : () -> ()
    ^bb1:  // pred: ^bb0
      "unregistered.return"() : () -> ()
    }) : () -> ()
  }) : () -> ()
}) : () -> ()

// -----
"builtin.module"() ({
  "func.func"() <{function_type = () -> (), sym_name = "undo_child_created_before_parent"}> ({
    "test.illegal_op_with_region_anchor"() : () -> ()
    "func.return"() : () -> ()
  }) : () -> ()
}) : () -> ()

// -----
"builtin.module"() ({
  "func.func"() <{function_type = () -> i32, sym_name = "create_unregistered_op_in_pattern"}> ({
    %0 = "test.illegal_op_g"() : () -> i32
    "test.return"(%0) : (i32) -> ()
  }) : () -> ()
}) : () -> ()

// -----
"builtin.module"() ({
  "func.func"() <{function_type = () -> (), sym_name = "test_move_op_before_rollback"}> ({
    "test.one_region_op"() ({
      %0 = "test.hoist_me"() : () -> i32
      "test.valid"(%0) : (i32) -> ()
    }) : () -> ()
    "test.return"() : () -> ()
  }) : () -> ()
}) : () -> ()

// -----
"builtin.module"() ({
  "func.func"() <{function_type = () -> (), sym_name = "test_undo_block_move_detached"}> ({
    "test.undo_detached_block_move"() ({
    ^bb0(%arg0: i64):
      "test.return"() : () -> ()
    }) : () -> ()
    "test.return"() : () -> ()
  }) : () -> ()
}) : () -> ()

// -----
"builtin.module"() ({
  "func.func"() <{function_type = () -> (), sym_name = "test_undo_region_clone"}> ({
    "test.region"() ({
    ^bb0(%arg0: i64):
      "test.invalid"(%arg0) : (i64) -> ()
    }) {legalizer.should_clone} : () -> ()
    %0 = "test.illegal_op_f"() : () -> i32
    "test.return"() : () -> ()
  }) : () -> ()
}) : () -> ()

// -----
"builtin.module"() ({
  "func.func"() <{function_type = () -> i32, sym_name = "create_unregistered_op_in_pattern"}> ({
    %0 = "test.illegal_op_g"() : () -> i32
    "test.return"(%0) : (i32) -> ()
  }) : () -> ()
}) : () -> ()

// -----
"builtin.module"() ({
  "func.func"() <{function_type = () -> (), sym_name = "test_failed_preorder_legalization"}> ({
    "test.post_order_legalization"() ({
      %0 = "test.illegal_op_g"() : () -> i32
      "test.return"(%0) : (i32) -> ()
    }) : () -> ()
    "func.return"() : () -> ()
  }) : () -> ()
}) : () -> ()

