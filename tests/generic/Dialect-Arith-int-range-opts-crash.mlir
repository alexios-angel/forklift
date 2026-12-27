"builtin.module"() ({
  "func.func"() <{function_type = () -> !test.i32, sym_name = "repro_crash"}> ({
    %0 = "arith.constant"() <{value = 1 : i32}> : () -> i32
    %1 = "test.region_type_changer"(%0) ({
    ^bb0(%arg0: i32):
      "test.types_compat_yield"(%arg0) : (i32) -> ()
    }) : (i32) -> !test.i32
    "func.return"(%1) : (!test.i32) -> ()
  }) : () -> ()
}) : () -> ()

