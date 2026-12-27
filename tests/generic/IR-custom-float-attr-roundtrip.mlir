"builtin.module"() ({
  "func.func"() <{function_type = () -> (), sym_name = "test_enum_attr_roundtrip"}> ({
    "test.op"() {attr = #test.custom_float<"float" : 2.>} : () -> ()
    "test.op"() {attr = #test.custom_float<"double" : 2.>} : () -> ()
    "test.op"() {attr = #test.custom_float<"fp80" : 2.>} : () -> ()
    "test.op"() {attr = #test.custom_float<"float" : 0x7FC00000>} : () -> ()
    "test.op"() {attr = #test.custom_float<"double" : 0x7FF0000001000000>} : () -> ()
    "test.op"() {attr = #test.custom_float<"fp80" : 0x7FFFC000000000100000>} : () -> ()
    "func.return"() : () -> ()
  }) : () -> ()
}) : () -> ()

// -----
"builtin.module"() ({
  "test.op"() {attr = #test.custom_float<"float" : 42>} : () -> ()
}) : () -> ()

// -----
"builtin.module"() ({
  "test.op"() {attr = #test.custom_float<"float" : 0x7FC000000>} : () -> ()
}) : () -> ()

// -----
"builtin.module"() ({
  "test.op"() {attr = #test.custom_float<"double" : 0x7FC000007FC0000000>} : () -> ()
}) : () -> ()

// -----
"builtin.module"() ({
  "test.op"() {attr = #test.custom_float<"fp80" : 0x7FC0000007FC0000007FC000000>} : () -> ()
}) : () -> ()

// -----
"builtin.module"() ({
  "test.op"() {attr = #test.custom_float<"float" : "blabla">} : () -> ()
}) : () -> ()

