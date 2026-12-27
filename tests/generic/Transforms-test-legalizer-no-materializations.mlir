"builtin.module"() ({
  "func.func"() <{function_type = (i16, i64) -> (), sym_name = "dropped_input_in_use"}> ({
  ^bb0(%arg0: i16, %arg1: i64):
    "work"(%arg0) : (i16) -> ()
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
  "func.func"() <{function_type = () -> (), sym_name = "remap_moved_region_args"}> ({
    "test.region"() ({
    ^bb0(%arg0: i64, %arg1: i16, %arg2: i64, %arg3: f32):
      "test.invalid"(%arg0, %arg2, %arg3) : (i64, i64, f32) -> ()
    }) : () -> ()
    "func.return"() : () -> ()
  }) : () -> ()
}) : () -> ()

// -----
"builtin.module"() ({
  "func.func"() <{function_type = () -> (), sym_name = "remap_cloned_region_args"}> ({
    "test.region"() ({
    ^bb0(%arg0: i64, %arg1: i16, %arg2: i64, %arg3: f32):
      "test.invalid"(%arg0, %arg2, %arg3) : (i64, i64, f32) -> ()
    }) {legalizer.should_clone} : () -> ()
    "func.return"() : () -> ()
  }) : () -> ()
}) : () -> ()

