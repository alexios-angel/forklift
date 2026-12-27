"builtin.module"() ({
^bb0:
}) : () -> ()

// -----
"builtin.module"() ({
  "func.func"() <{function_type = () -> (), sym_name = "wrong_string_prop_type"}> ({
    "test.with_properties"() <{b = "foo", c = 32 : i64}> : () -> ()
    "func.return"() : () -> ()
  }) : () -> ()
}) : () -> ()

// -----
"builtin.module"() ({
  "func.func"() <{function_type = () -> (), sym_name = "wrong_bool_prop_type"}> ({
    "test.with_properties"() <{b = "foo", flag = "bar"}> : () -> ()
    "func.return"() : () -> ()
  }) : () -> ()
}) : () -> ()

// -----
"builtin.module"() ({
  "func.func"() <{function_type = () -> (), sym_name = "wrong_integer_prop_type"}> ({
    "test.with_properties"() <{a = "bar", b = "foo"}> : () -> ()
    "func.return"() : () -> ()
  }) : () -> ()
}) : () -> ()

// -----
"builtin.module"() ({
  "func.func"() <{function_type = () -> (), sym_name = "wrong_dense_i64_array_prop_type"}> ({
    "test.with_properties"() <{array = array<i32: 1, 2, 3, 4>, b = "foo"}> : () -> ()
    "func.return"() : () -> ()
  }) : () -> ()
}) : () -> ()

// -----
"builtin.module"() ({
  "func.func"() <{function_type = () -> (), sym_name = "wrong_dense_i32_array_prop_type"}> ({
    "test.with_properties"() <{array32 = array<i64: 5, 6>, b = "foo"}> : () -> ()
    "func.return"() : () -> ()
  }) : () -> ()
}) : () -> ()

// -----
"builtin.module"() ({
  "func.func"() <{function_type = () -> (), sym_name = "valid_all_properties"}> ({
    "test.with_properties"() <{a = 32 : i64, array = array<i64: 1, 2, 3, 4>, array32 = array<i32: 5, 6>, b = "foo", c = "bar", flag = true}> : () -> ()
    "func.return"() : () -> ()
  }) : () -> ()
}) : () -> ()

