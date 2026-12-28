module {
  func.func @verifyDirectPattern() -> i32 {
    %0 = "test.illegal_op_a"() : () -> i32
    return %0 : i32
  }
}

// -----
module {
  func.func @verifyLargerBenefit() -> i32 {
    %0 = "test.illegal_op_c"() : () -> i32
    return %0 : i32
  }
}

// -----
module {
  func.func @remap_input_1_to_1(%arg0: i64) {
    "test.invalid"(%arg0) : (i64) -> ()
  }
}

// -----
module {
  func.func @remap_input_1_to_N(%arg0: f32) -> f32 {
    "test.return"(%arg0) : (f32) -> ()
  }
}

// -----
module {
  func.func @remap_input_1_to_N_remaining_use(%arg0: f32) {
    "work"(%arg0) : (f32) -> ()
  }
}

// -----
module {
  func.func @remap_materialize_1_to_1(%arg0: i42) {
    "work"(%arg0) : (i42) -> ()
    "test.return"() : () -> ()
  }
}

// -----
module {
  func.func @remap_input_to_self(%arg0: index) {
    "work"(%arg0) : (index) -> ()
  }
}

// -----
module {
  func.func @remap_multi(%arg0: i64, %arg1: i16, %arg2: i64) -> (i64, i64) {
    "test.invalid"(%arg0, %arg2) : (i64, i64) -> ()
  }
}

// -----
module {
  func.func @no_remap_nested() {
    "foo.region"() ({
    ^bb0(%arg0: f64, %arg1: i16, %arg2: f64):
      "test.invalid"(%arg0, %arg2) : (f64, f64) -> ()
    }) : () -> ()
    return
  }
}

// -----
module {
  func.func @remap_drop_region() {
    "test.drop_region_op"() ({
    ^bb0(%arg0: i64, %arg1: i16, %arg2: i64, %arg3: f32):
      "test.invalid"(%arg0, %arg2, %arg3) : (i64, i64, f32) -> ()
    }) : () -> ()
    return
  }
}

// -----
module {
  func.func @dropped_input_in_use(%arg0: i16, %arg1: i64) {
    "work"(%arg0) : (i16) -> ()
  }
}

// -----
module {
  func.func @up_to_date_replacement(%arg0: i8) -> i8 {
    %0 = "test.rewrite"(%arg0) : (i8) -> i8
    %1 = "test.rewrite"(%0) : (i8) -> i8
    return %1 : i8
  }
}

// -----
module {
  func.func @remove_foldable_op(%arg0: i32) -> i32 {
    %0 = "test.op_with_region_fold"(%arg0) ({
      "foo.op_with_region_terminator"() : () -> ()
    }) : (i32) -> i32
    return %0 : i32
  }
}

// -----
module {
  func.func @create_block() {
    "test.create_block"() : () -> ()
    return
  }
}

// -----
module {
  func.func @replace_block_arg_1_to_n() {
    "test.legal_op"() ({
    ^bb0(%arg0: i32, %arg1: i16):
      "test.value_replace"(%arg0, %arg1) : (i32, i16) -> ()
      "test.return"(%arg0) : (i32) -> ()
    }) : () -> ()
    "test.return"() : () -> ()
  }
}

// -----
module {
  func.func @replace_op_result_1_to_n() -> i32 {
    %0 = "test.legal_op"() : () -> i32
    %1 = "test.legal_op"() : () -> i16
    "test.value_replace"(%0, %1) : (i32, i16) -> ()
    "test.return"(%0) : (i32) -> ()
  }
}

// -----
module {
  func.func @blackhole() {
    %0 = "test.blackhole_producer"() : () -> i32
    "test.blackhole"(%0) : (i32) -> ()
    return
  }
}

// -----
module {
  func.func private @callee() -> (f32, i24)
  func.func @caller() {
    %0:2 = call @callee() : () -> (f32, i24)
    "test.some_user"(%0#0, %0#1) : (f32, i24) -> ()
    "test.return"() : () -> ()
  }
}

// -----
module {
  func.func @use_of_replaced_bbarg(%arg0: i64) {
    %0 = "test.op_with_region_fold"(%arg0) ({
      "foo.op_with_region_terminator"() : () -> ()
    }) : (i64) -> i64
    "test.invalid"(%0) : (i64) -> ()
  }
}

// -----
module {
  func.func @fold_legalization() -> i32 {
    %0 = "test.op_in_place_self_fold"() : () -> i32
    "test.return"(%0) : (i32) -> ()
  }
}

// -----
module {
  func.func @convert_detached_signature() {
    "test.detached_signature_conversion"() ({
    ^bb0(%arg0: i64):
      "test.return"() : () -> ()
    }) : () -> ()
    "test.return"() : () -> ()
  }
}

// -----
module {
  func.func @circular_mapping() {
    %0 = "test.erase_op"() ({
      "test.dummy_op_lvl_1"() ({
        "test.dummy_op_lvl_2"() : () -> ()
      }) : () -> ()
    }) : () -> i64
    "test.drop_operands_and_replace_with_valid"(%0) : (i64) -> ()
  }
}

// -----
module {
  func.func @test_multiple_1_to_n_replacement() {
    %0 = "test.multiple_1_to_n_replacement"() : () -> f16
    "test.invalid"(%0) : (f16) -> ()
  }
}

// -----
module {
  func.func @test_lookup_without_converter() {
    %0 = "test.replace_with_valid_producer"() {type = i16} : () -> i64
    "test.replace_with_valid_consumer"(%0) {with_converter} : (i64) -> ()
    "test.replace_with_valid_consumer"(%0) : (i64) -> ()
    return
  }
}

// -----
module {
  func.func @test_skip_1to1_pattern(%arg0: f32) {
    "test.type_consumer"(%arg0) : (f32) -> ()
    return
  }
}

// -----
module {
  func.func @test_working_1to1_pattern(%arg0: f16) {
    "test.type_consumer"(%arg0) : (f16) -> ()
    "test.return"() : () -> ()
  }
}

// -----
module {
  func.func @test_preorder_legalization() {
    "test.post_order_legalization"() ({
    ^bb0(%arg0: i64):
      "test.remaining_consumer"(%arg0) : (i64) -> ()
      "test.legal_op"() ({
        "test.invalid"(%arg0) : (i64) -> ()
      }) : () -> ()
      "test.invalid"(%arg0) : (i64) -> ()
    }) : () -> ()
    return
  }
}

