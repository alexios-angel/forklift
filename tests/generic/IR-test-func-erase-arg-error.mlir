"builtin.module"() ({
  "func.func"() <{arg_attrs = [{test.erase_this_arg}, {test.erase_this_arg}], function_type = (f32, f32) -> (f32, f32), sym_name = "f"}> ({
  ^bb0(%arg0: f32, %arg1: f32):
    "func.return"(%arg0, %arg1) : (f32, f32) -> ()
  }) : () -> ()
}) : () -> ()

// -----
"builtin.module"() ({
  "func.func"() <{arg_attrs = [{test.erase_this_arg}], function_type = (f32) -> (), sym_name = "ext", sym_visibility = "private"}> ({
  }) : () -> ()
}) : () -> ()

