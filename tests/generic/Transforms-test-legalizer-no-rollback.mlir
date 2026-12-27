"builtin.module"() ({
  "func.func"() <{function_type = (i42) -> (), sym_name = "conditional_replacement"}> ({
  ^bb0(%arg0: i42):
    %0 = "test.legal_op"() : () -> i42
    "test.dummy_user_1"(%arg0) {replace_uses} : (i42) -> ()
    "test.dummy_user_2"(%arg0) : (i42) -> ()
    "test.value_replace"(%arg0, %0) {conditional} : (i42, i42) -> ()
    "test.return"() : () -> ()
  }) : () -> ()
}) : () -> ()

