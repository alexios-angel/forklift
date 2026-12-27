"builtin.module"() ({
  "func.func"() <{function_type = () -> (), sym_name = "test_invalid_attr"}> ({
    "test.op_with_enum"() {value = 1 : index} : () -> ()
  }) : () -> ()
}) : () -> ()

// -----
"builtin.module"() ({
  "func.func"() <{function_type = () -> (), sym_name = "test_bad_integer"}> ({
    "test.op_with_enum_prop"() <{value = 4 : i32}> : () -> ()
  }) : () -> ()
}) : () -> ()

// -----
"builtin.module"() ({
  "func.func"() <{function_type = () -> (), sym_name = "test_bit_enum_prop_bad_value"}> ({
    "test.op_with_bit_enum_prop"() <{value1 = 7 : i32, value2 = 8 : i32}> : () -> ()
    "func.return"() : () -> ()
  }) : () -> ()
}) : () -> ()

