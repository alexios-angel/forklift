"builtin.module"() ({
  "func.func"() <{function_type = () -> (), sym_name = "test_struct_attr_roundtrip"}> ({
    "test.op"() {attr = #test.custom_struct<type_str = "struct", value = 2, opt_value = [3, 3]>} : () -> ()
    "test.op"() {attr = #test.custom_struct<type_str = "struct", value = ?, opt_value = 1>} : () -> ()
    "test.op"() {attr = #test.custom_struct<value = 2, type_str = "struct", opt_value = [3, 3]>} : () -> ()
    "test.op"() {attr = #test.custom_struct<type_str = "struct", value = 2>} : () -> ()
    "test.op"() {attr = #test.custom_struct<value = 2, type_str = "struct">} : () -> ()
    "func.return"() : () -> ()
  }) : () -> ()
}) : () -> ()

// -----
"builtin.module"() ({
  "test.op"() {attr = #test.custom_struct<type_str = "struct">} : () -> ()
}) : () -> ()

// -----
"builtin.module"() ({
  "test.op"() {attr = #test.custom_struct<"struct", 2>} : () -> ()
}) : () -> ()

// -----
"builtin.module"() ({
  "test.op"() {attr = #test.custom_struct<"struct", value = 2, opt_value = [3, 3]>} : () -> ()
}) : () -> ()

// -----
"builtin.module"() ({
  "test.op"() {attr = #test.custom_struct<type_str = "struct", 2>} : () -> ()
}) : () -> ()

// -----
"builtin.module"() ({
  "test.op"() {attr = #test.custom_struct<type_str2 = "struct", value = 2>} : () -> ()
}) : () -> ()

// -----
"builtin.module"() ({
  "test.op"() {attr = #test.custom_struct<type_str = "struct", type_str = "struct2", value = 2>} : () -> ()
}) : () -> ()

// -----
"builtin.module"() ({
  "test.op"() {attr = #test.custom_struct<type_str "struct", value = 2>} : () -> ()
}) : () -> ()

