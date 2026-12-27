"builtin.module"() ({
  "builtin.module"() ({
    "func.func"() <{function_type = (memref<1xi8, 1>, memref<2xi8, 1>, memref<3xi8, 1>) -> (), sym_name = "func_with_reverse_order_no_result_no_calls", sym_visibility = "private"}> ({
    ^bb0(%arg1: memref<1xi8, 1>, %arg2: memref<2xi8, 1>, %arg3: memref<3xi8, 1>):
      %3 = "arith.constant"() <{value = 0 : index}> : () -> index
      %4 = "memref.view"(%arg1, %3) : (memref<1xi8, 1>, index) -> memref<1xi8, 1>
      %5 = "memref.view"(%arg2, %3) : (memref<2xi8, 1>, index) -> memref<2xi8, 1>
      %6 = "memref.view"(%arg3, %3) : (memref<3xi8, 1>, index) -> memref<3xi8, 1>
      "func.return"() : () -> ()
    }) : () -> ()
  }) : () -> ()
  "builtin.module"() ({
    "transform.named_sequence"() <{arg_attrs = [{transform.readonly}], function_type = (!transform.any_op) -> (), sym_name = "__transform_main"}> ({
    ^bb0(%arg0: !transform.any_op):
      %0 = "transform.structured.match"(%arg0) <{ops = ["func.func"]}> : (!transform.any_op) -> !transform.any_op
      %1 = "transform.get_parent_op"(%0) <{nth_parent = 1 : i64}> : (!transform.any_op) -> !transform.any_op
      %2:2 = "transform.func.replace_func_signature"(%1) <{args_interchange = array<i32: 0, 2, 1>, function_name = @func_not_in_module, results_interchange = array<i32>}> : (!transform.any_op) -> (!transform.any_op, !transform.any_op)
      "transform.yield"() : () -> ()
    }) : () -> ()
  }) {transform.with_named_sequence} : () -> ()
}) : () -> ()

// -----
"builtin.module"() ({
  "builtin.module"() ({
    "func.func"() <{function_type = (memref<1xi8, 1>, memref<2xi8, 1>, memref<3xi8, 1>) -> (), sym_name = "func_with_reverse_order_no_result_no_calls", sym_visibility = "private"}> ({
    ^bb0(%arg1: memref<1xi8, 1>, %arg2: memref<2xi8, 1>, %arg3: memref<3xi8, 1>):
      %3 = "arith.constant"() <{value = 0 : index}> : () -> index
      %4 = "memref.view"(%arg1, %3) : (memref<1xi8, 1>, index) -> memref<1xi8, 1>
      %5 = "memref.view"(%arg2, %3) : (memref<2xi8, 1>, index) -> memref<2xi8, 1>
      %6 = "memref.view"(%arg3, %3) : (memref<3xi8, 1>, index) -> memref<3xi8, 1>
      "func.return"() : () -> ()
    }) : () -> ()
  }) : () -> ()
  "builtin.module"() ({
    "transform.named_sequence"() <{arg_attrs = [{transform.readonly}], function_type = (!transform.any_op) -> (), sym_name = "__transform_main"}> ({
    ^bb0(%arg0: !transform.any_op):
      %0 = "transform.structured.match"(%arg0) <{ops = ["func.func"]}> : (!transform.any_op) -> !transform.any_op
      %1 = "transform.get_parent_op"(%0) <{nth_parent = 1 : i64}> : (!transform.any_op) -> !transform.any_op
      %2:2 = "transform.func.replace_func_signature"(%1) <{args_interchange = array<i32: 0, 2>, function_name = @func_with_reverse_order_no_result_no_calls, results_interchange = array<i32>}> : (!transform.any_op) -> (!transform.any_op, !transform.any_op)
      "transform.yield"() : () -> ()
    }) : () -> ()
  }) {transform.with_named_sequence} : () -> ()
}) : () -> ()

// -----
"builtin.module"() ({
  "builtin.module"() ({
    "func.func"() <{function_type = (memref<1xi8, 1>, memref<2xi8, 1>, memref<3xi8, 1>) -> (), sym_name = "func_with_reverse_order_no_result_no_calls", sym_visibility = "private"}> ({
    ^bb0(%arg1: memref<1xi8, 1>, %arg2: memref<2xi8, 1>, %arg3: memref<3xi8, 1>):
      %3 = "arith.constant"() <{value = 0 : index}> : () -> index
      %4 = "memref.view"(%arg1, %3) : (memref<1xi8, 1>, index) -> memref<1xi8, 1>
      %5 = "memref.view"(%arg2, %3) : (memref<2xi8, 1>, index) -> memref<2xi8, 1>
      %6 = "memref.view"(%arg3, %3) : (memref<3xi8, 1>, index) -> memref<3xi8, 1>
      "func.return"() : () -> ()
    }) : () -> ()
  }) : () -> ()
  "builtin.module"() ({
    "transform.named_sequence"() <{arg_attrs = [{transform.readonly}], function_type = (!transform.any_op) -> (), sym_name = "__transform_main"}> ({
    ^bb0(%arg0: !transform.any_op):
      %0 = "transform.structured.match"(%arg0) <{ops = ["func.func"]}> : (!transform.any_op) -> !transform.any_op
      %1 = "transform.get_parent_op"(%0) <{nth_parent = 1 : i64}> : (!transform.any_op) -> !transform.any_op
      %2:2 = "transform.func.replace_func_signature"(%1) <{args_interchange = array<i32: 0, 2, 1>, function_name = @func_with_reverse_order_no_result_no_calls, results_interchange = array<i32: 0>}> : (!transform.any_op) -> (!transform.any_op, !transform.any_op)
      "transform.yield"() : () -> ()
    }) : () -> ()
  }) {transform.with_named_sequence} : () -> ()
}) : () -> ()

// -----
"builtin.module"() ({
  "builtin.module"() ({
    "func.func"() <{function_type = (memref<1xi8, 1>, memref<2xi8, 1>, memref<3xi8, 1>) -> (), sym_name = "func_with_reverse_order_no_result_no_calls", sym_visibility = "private"}> ({
    ^bb0(%arg1: memref<1xi8, 1>, %arg2: memref<2xi8, 1>, %arg3: memref<3xi8, 1>):
      %3 = "arith.constant"() <{value = 0 : index}> : () -> index
      %4 = "memref.view"(%arg1, %3) : (memref<1xi8, 1>, index) -> memref<1xi8, 1>
      %5 = "memref.view"(%arg2, %3) : (memref<2xi8, 1>, index) -> memref<2xi8, 1>
      %6 = "memref.view"(%arg3, %3) : (memref<3xi8, 1>, index) -> memref<3xi8, 1>
      "func.return"() : () -> ()
    }) : () -> ()
  }) : () -> ()
  "builtin.module"() ({
    "transform.named_sequence"() <{arg_attrs = [{transform.readonly}], function_type = (!transform.any_op) -> (), sym_name = "__transform_main"}> ({
    ^bb0(%arg0: !transform.any_op):
      %0 = "transform.structured.match"(%arg0) <{ops = ["func.func"]}> : (!transform.any_op) -> !transform.any_op
      %1 = "transform.get_parent_op"(%0) <{nth_parent = 1 : i64}> : (!transform.any_op) -> !transform.any_op
      %2:2 = "transform.func.replace_func_signature"(%1) <{args_interchange = array<i32: 0, 2, 2>, function_name = @func_with_reverse_order_no_result_no_calls, results_interchange = array<i32>}> : (!transform.any_op) -> (!transform.any_op, !transform.any_op)
      "transform.yield"() : () -> ()
    }) : () -> ()
  }) {transform.with_named_sequence} : () -> ()
}) : () -> ()

// -----
"builtin.module"() ({
  "func.func"() <{function_type = (memref<1xi8, 1>, memref<2xi8, 1>, memref<3xi8, 1>) -> (), sym_name = "func_with_no_duplicate_args", sym_visibility = "private"}> ({
  ^bb0(%arg4: memref<1xi8, 1>, %arg5: memref<2xi8, 1>, %arg6: memref<3xi8, 1>):
    %1 = "arith.constant"() <{value = 0 : index}> : () -> index
    %2 = "memref.view"(%arg4, %1) : (memref<1xi8, 1>, index) -> memref<1xi8, 1>
    %3 = "memref.view"(%arg5, %1) : (memref<2xi8, 1>, index) -> memref<2xi8, 1>
    %4 = "memref.view"(%arg6, %1) : (memref<3xi8, 1>, index) -> memref<3xi8, 1>
    "func.return"() : () -> ()
  }) : () -> ()
  "func.func"() <{function_type = (memref<1xi8, 1>, memref<2xi8, 1>, memref<3xi8, 1>) -> (), sym_name = "func_with_no_duplicate_args_caller"}> ({
  ^bb0(%arg1: memref<1xi8, 1>, %arg2: memref<2xi8, 1>, %arg3: memref<3xi8, 1>):
    "func.call"(%arg1, %arg2, %arg3) <{callee = @func_with_no_duplicate_args}> : (memref<1xi8, 1>, memref<2xi8, 1>, memref<3xi8, 1>) -> ()
    "func.return"() : () -> ()
  }) : () -> ()
  "builtin.module"() ({
    "transform.named_sequence"() <{function_type = (!transform.any_op) -> (), sym_name = "__transform_main"}> ({
    ^bb0(%arg0: !transform.any_op):
      %0:2 = "transform.func.deduplicate_func_args"(%arg0) <{function_name = @func_with_no_duplicate_args}> : (!transform.any_op) -> (!transform.any_op, !transform.any_op)
      "transform.yield"() : () -> ()
    }) : () -> ()
  }) {transform.with_named_sequence} : () -> ()
}) : () -> ()

// -----
"builtin.module"() ({
  "func.func"() <{function_type = (memref<1xi8, 1>, memref<2xi8, 1>, memref<3xi8, 1>) -> (), sym_name = "func_not_found", sym_visibility = "private"}> ({
  ^bb0(%arg1: memref<1xi8, 1>, %arg2: memref<2xi8, 1>, %arg3: memref<3xi8, 1>):
    %1 = "arith.constant"() <{value = 0 : index}> : () -> index
    %2 = "memref.view"(%arg1, %1) : (memref<1xi8, 1>, index) -> memref<1xi8, 1>
    %3 = "memref.view"(%arg2, %1) : (memref<2xi8, 1>, index) -> memref<2xi8, 1>
    %4 = "memref.view"(%arg3, %1) : (memref<3xi8, 1>, index) -> memref<3xi8, 1>
    "func.return"() : () -> ()
  }) : () -> ()
  "builtin.module"() ({
    "transform.named_sequence"() <{function_type = (!transform.any_op) -> (), sym_name = "__transform_main"}> ({
    ^bb0(%arg0: !transform.any_op):
      %0:2 = "transform.func.deduplicate_func_args"(%arg0) <{function_name = @non_existent_func}> : (!transform.any_op) -> (!transform.any_op, !transform.any_op)
      "transform.yield"() : () -> ()
    }) : () -> ()
  }) {transform.with_named_sequence} : () -> ()
}) : () -> ()

// -----
"builtin.module"() ({
  "func.func"() <{function_type = (memref<1xi8, 1>, memref<1xi8, 1>) -> (), sym_name = "func_with_multiple_calls", sym_visibility = "private"}> ({
  ^bb0(%arg5: memref<1xi8, 1>, %arg6: memref<1xi8, 1>):
    %1 = "arith.constant"() <{value = 0 : index}> : () -> index
    %2 = "memref.view"(%arg5, %1) : (memref<1xi8, 1>, index) -> memref<1xi8, 1>
    %3 = "memref.view"(%arg6, %1) : (memref<1xi8, 1>, index) -> memref<1xi8, 1>
    "func.return"() : () -> ()
  }) : () -> ()
  "func.func"() <{function_type = (memref<1xi8, 1>, memref<2xi8, 1>) -> (), sym_name = "func_with_multiple_calls_caller1"}> ({
  ^bb0(%arg3: memref<1xi8, 1>, %arg4: memref<2xi8, 1>):
    "func.call"(%arg3, %arg3) <{callee = @func_with_multiple_calls}> : (memref<1xi8, 1>, memref<1xi8, 1>) -> ()
    "func.return"() : () -> ()
  }) : () -> ()
  "func.func"() <{function_type = (memref<1xi8, 1>, memref<2xi8, 1>) -> (), sym_name = "func_with_multiple_calls_caller2"}> ({
  ^bb0(%arg1: memref<1xi8, 1>, %arg2: memref<2xi8, 1>):
    "func.call"(%arg1, %arg1) <{callee = @func_with_multiple_calls}> : (memref<1xi8, 1>, memref<1xi8, 1>) -> ()
    "func.return"() : () -> ()
  }) : () -> ()
  "builtin.module"() ({
    "transform.named_sequence"() <{function_type = (!transform.any_op) -> (), sym_name = "__transform_main"}> ({
    ^bb0(%arg0: !transform.any_op):
      %0:2 = "transform.func.deduplicate_func_args"(%arg0) <{function_name = @func_with_multiple_calls}> : (!transform.any_op) -> (!transform.any_op, !transform.any_op)
      "transform.yield"() : () -> ()
    }) : () -> ()
  }) {transform.with_named_sequence} : () -> ()
}) : () -> ()

// -----
"builtin.module"() ({
  "func.func"() <{function_type = (memref<1xi8, 1>, memref<1xi8, 1>) -> (), sym_name = "func_with_no_calls", sym_visibility = "private"}> ({
  ^bb0(%arg1: memref<1xi8, 1>, %arg2: memref<1xi8, 1>):
    %1 = "arith.constant"() <{value = 0 : index}> : () -> index
    %2 = "memref.view"(%arg1, %1) : (memref<1xi8, 1>, index) -> memref<1xi8, 1>
    %3 = "memref.view"(%arg2, %1) : (memref<1xi8, 1>, index) -> memref<1xi8, 1>
    "func.return"() : () -> ()
  }) : () -> ()
  "func.func"() <{function_type = () -> (), sym_name = "some_other_func"}> ({
    "func.return"() : () -> ()
  }) : () -> ()
  "builtin.module"() ({
    "transform.named_sequence"() <{function_type = (!transform.any_op) -> (), sym_name = "__transform_main"}> ({
    ^bb0(%arg0: !transform.any_op):
      %0:2 = "transform.func.deduplicate_func_args"(%arg0) <{function_name = @func_with_no_calls}> : (!transform.any_op) -> (!transform.any_op, !transform.any_op)
      "transform.yield"() : () -> ()
    }) : () -> ()
  }) {transform.with_named_sequence} : () -> ()
}) : () -> ()

