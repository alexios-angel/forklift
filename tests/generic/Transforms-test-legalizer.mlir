"builtin.module"() ({
  "func.func"() <{function_type = () -> i32, sym_name = "verifyDirectPattern"}> ({
    %0 = "test.illegal_op_a"() : () -> i32
    "func.return"(%0) : (i32) -> ()
  }) : () -> ()
}) : () -> ()

// -----
"builtin.module"() ({
  "func.func"() <{function_type = () -> i32, sym_name = "verifyLargerBenefit"}> ({
    %0 = "test.illegal_op_c"() : () -> i32
    "func.return"(%0) : (i32) -> ()
  }) : () -> ()
}) : () -> ()

// -----
"builtin.module"() ({
  "func.func"() <{function_type = (i16) -> (), sym_name = "remap_input_1_to_0", sym_visibility = "private"}> ({
  }) : () -> ()
}) : () -> ()

// -----
"builtin.module"() ({
  "func.func"() <{function_type = (i64) -> (), sym_name = "remap_input_1_to_1"}> ({
  ^bb0(%arg1: i64):
    "test.invalid"(%arg1) : (i64) -> ()
  }) : () -> ()
  "func.func"() <{function_type = (i64) -> (), sym_name = "remap_call_1_to_1"}> ({
  ^bb0(%arg0: i64):
    "func.call"(%arg0) <{callee = @remap_input_1_to_1}> : (i64) -> ()
    "func.return"() : () -> ()
  }) : () -> ()
}) : () -> ()

// -----
"builtin.module"() ({
  "func.func"() <{function_type = (f32) -> f32, sym_name = "remap_input_1_to_N"}> ({
  ^bb0(%arg0: f32):
    "test.return"(%arg0) : (f32) -> ()
  }) : () -> ()
}) : () -> ()

// -----
"builtin.module"() ({
  "func.func"() <{function_type = (f32) -> (), sym_name = "remap_input_1_to_N_remaining_use"}> ({
  ^bb0(%arg1: f32):
    "work"(%arg1) : (f32) -> ()
  }) : () -> ()
  "func.func"() <{function_type = (i42) -> (), sym_name = "remap_materialize_1_to_1"}> ({
  ^bb0(%arg0: i42):
    "work"(%arg0) : (i42) -> ()
    "test.return"() : () -> ()
  }) : () -> ()
}) : () -> ()

// -----
"builtin.module"() ({
  "func.func"() <{function_type = (index) -> (), sym_name = "remap_input_to_self"}> ({
  ^bb0(%arg3: index):
    "work"(%arg3) : (index) -> ()
  }) : () -> ()
  "func.func"() <{function_type = (i64, i16, i64) -> (i64, i64), sym_name = "remap_multi"}> ({
  ^bb0(%arg0: i64, %arg1: i16, %arg2: i64):
    "test.invalid"(%arg0, %arg2) : (i64, i64) -> ()
  }) : () -> ()
}) : () -> ()

// -----
"builtin.module"() ({
  "func.func"() <{function_type = () -> (), sym_name = "no_remap_nested"}> ({
    "foo.region"() ({
    ^bb0(%arg0: f64, %arg1: i16, %arg2: f64):
      "test.invalid"(%arg0, %arg2) : (f64, f64) -> ()
    }) : () -> ()
    "func.return"() : () -> ()
  }) : () -> ()
}) : () -> ()

// -----
"builtin.module"() ({
  "func.func"() <{function_type = () -> (), sym_name = "remap_drop_region"}> ({
    "test.drop_region_op"() ({
    ^bb0(%arg0: i64, %arg1: i16, %arg2: i64, %arg3: f32):
      "test.invalid"(%arg0, %arg2, %arg3) : (i64, i64, f32) -> ()
    }) : () -> ()
    "func.return"() : () -> ()
  }) : () -> ()
}) : () -> ()

// -----
"builtin.module"() ({
  "func.func"() <{function_type = (i16, i64) -> (), sym_name = "dropped_input_in_use"}> ({
  ^bb0(%arg0: i16, %arg1: i64):
    "work"(%arg0) : (i16) -> ()
  }) : () -> ()
}) : () -> ()

// -----
"builtin.module"() ({
  "func.func"() <{function_type = (i8) -> i8, sym_name = "up_to_date_replacement"}> ({
  ^bb0(%arg0: i8):
    %0 = "test.rewrite"(%arg0) : (i8) -> i8
    %1 = "test.rewrite"(%0) : (i8) -> i8
    "func.return"(%1) : (i8) -> ()
  }) : () -> ()
}) : () -> ()

// -----
"builtin.module"() ({
  "func.func"() <{function_type = (i32) -> i32, sym_name = "remove_foldable_op"}> ({
  ^bb0(%arg0: i32):
    %0 = "test.op_with_region_fold"(%arg0) ({
      "foo.op_with_region_terminator"() : () -> ()
    }) : (i32) -> i32
    "func.return"(%0) : (i32) -> ()
  }) : () -> ()
}) : () -> ()

// -----
"builtin.module"() ({
  "func.func"() <{function_type = () -> (), sym_name = "create_block"}> ({
    "test.create_block"() : () -> ()
    "func.return"() : () -> ()
  }) : () -> ()
}) : () -> ()

// -----
"builtin.module"() ({
  "func.func"() <{function_type = () -> i32, sym_name = "fail_to_convert_illegal_op"}> ({
    %0 = "test.illegal_op_f"() : () -> i32
    "func.return"(%0) : (i32) -> ()
  }) : () -> ()
}) : () -> ()

// -----
"builtin.module"() ({
  "func.func"() <{function_type = () -> (), sym_name = "replace_block_arg_1_to_n"}> ({
    "test.legal_op"() ({
    ^bb0(%arg0: i32, %arg1: i16):
      "test.value_replace"(%arg0, %arg1) : (i32, i16) -> ()
      "test.return"(%arg0) : (i32) -> ()
    }) : () -> ()
    "test.return"() : () -> ()
  }) : () -> ()
}) : () -> ()

// -----
"builtin.module"() ({
  "func.func"() <{function_type = () -> i32, sym_name = "replace_op_result_1_to_n"}> ({
    %0 = "test.legal_op"() : () -> i32
    %1 = "test.legal_op"() : () -> i16
    "test.value_replace"(%0, %1) : (i32, i16) -> ()
    "test.return"(%0) : (i32) -> ()
  }) : () -> ()
}) : () -> ()

// -----
"builtin.module"() ({
  "func.func"() <{function_type = () -> (), sym_name = "blackhole"}> ({
    %0 = "test.blackhole_producer"() : () -> i32
    "test.blackhole"(%0) : (i32) -> ()
    "func.return"() : () -> ()
  }) : () -> ()
}) : () -> ()

// -----
"builtin.module"() ({
  "func.func"() <{function_type = () -> (f32, i24), sym_name = "callee", sym_visibility = "private"}> ({
  }) : () -> ()
  "func.func"() <{function_type = () -> (), sym_name = "caller"}> ({
    %0:2 = "func.call"() <{callee = @callee}> : () -> (f32, i24)
    "test.some_user"(%0#0, %0#1) : (f32, i24) -> ()
    "test.return"() : () -> ()
  }) : () -> ()
}) : () -> ()

// -----
"builtin.module"() ({
  "func.func"() <{function_type = (i64) -> (i64, i32, i32, f32), sym_name = "callee_multi_result", sym_visibility = "private"}> ({
  }) : () -> ()
}) : () -> ()

// -----
"builtin.module"() ({
  "func.func"() <{function_type = (i64) -> (), sym_name = "use_of_replaced_bbarg"}> ({
  ^bb0(%arg0: i64):
    %0 = "test.op_with_region_fold"(%arg0) ({
      "foo.op_with_region_terminator"() : () -> ()
    }) : (i64) -> i64
    "test.invalid"(%0) : (i64) -> ()
  }) : () -> ()
}) : () -> ()

// -----
"builtin.module"() ({
  "func.func"() <{function_type = () -> i32, sym_name = "fold_legalization"}> ({
    %0 = "test.op_in_place_self_fold"() : () -> i32
    "test.return"(%0) : (i32) -> ()
  }) : () -> ()
}) : () -> ()

// -----
"builtin.module"() ({
  "func.func"() <{function_type = () -> (), sym_name = "convert_detached_signature"}> ({
    "test.detached_signature_conversion"() ({
    ^bb0(%arg0: i64):
      "test.return"() : () -> ()
    }) : () -> ()
    "test.return"() : () -> ()
  }) : () -> ()
}) : () -> ()

// -----
"builtin.module"() ({
  "func.func"() <{function_type = () -> (), sym_name = "circular_mapping"}> ({
    %0 = "test.erase_op"() ({
      "test.dummy_op_lvl_1"() ({
        "test.dummy_op_lvl_2"() : () -> ()
      }) : () -> ()
    }) : () -> i64
    "test.drop_operands_and_replace_with_valid"(%0) : (i64) -> ()
  }) : () -> ()
}) : () -> ()

// -----
"builtin.module"() ({
  "func.func"() <{function_type = () -> (), sym_name = "test_multiple_1_to_n_replacement"}> ({
    %0 = "test.multiple_1_to_n_replacement"() : () -> f16
    "test.invalid"(%0) : (f16) -> ()
  }) : () -> ()
}) : () -> ()

// -----
"builtin.module"() ({
  "func.func"() <{function_type = () -> (), sym_name = "test_lookup_without_converter"}> ({
    %0 = "test.replace_with_valid_producer"() {type = i16} : () -> i64
    "test.replace_with_valid_consumer"(%0) {with_converter} : (i64) -> ()
    "test.replace_with_valid_consumer"(%0) : (i64) -> ()
    "func.return"() : () -> ()
  }) : () -> ()
}) : () -> ()

// -----
"builtin.module"() ({
  "func.func"() <{function_type = (f32) -> (), sym_name = "test_skip_1to1_pattern"}> ({
  ^bb0(%arg0: f32):
    "test.type_consumer"(%arg0) : (f32) -> ()
    "func.return"() : () -> ()
  }) : () -> ()
}) : () -> ()

// -----
"builtin.module"() ({
  "func.func"() <{function_type = (f16) -> (), sym_name = "test_working_1to1_pattern"}> ({
  ^bb0(%arg0: f16):
    "test.type_consumer"(%arg0) : (f16) -> ()
    "test.return"() : () -> ()
  }) : () -> ()
}) : () -> ()

// -----
"builtin.module"() ({
  "func.func"() <{function_type = () -> (), sym_name = "test_preorder_legalization"}> ({
    "test.post_order_legalization"() ({
    ^bb0(%arg0: i64):
      "test.remaining_consumer"(%arg0) : (i64) -> ()
      "test.legal_op"() ({
        "test.invalid"(%arg0) : (i64) -> ()
      }) : () -> ()
      "test.invalid"(%arg0) : (i64) -> ()
    }) : () -> ()
    "func.return"() : () -> ()
  }) : () -> ()
}) : () -> ()

