"builtin.module"() ({
  "func.func"() <{function_type = () -> (), sym_name = "succeededDynamicTypeVerifier"}> ({
    %0 = "unregistered_op"() : () -> !test.dynamic_singleton
    %1 = "unregistered_op"() : () -> !test.dynamic_pair<i32, f64>
    %2 = "unregistered_op"() : () -> !test.dynamic_pair<!test.dynamic_pair<i32, f64>, !test.dynamic_singleton>
    "func.return"() : () -> ()
  }) : () -> ()
}) : () -> ()

// -----
"builtin.module"() ({
  "func.func"() <{function_type = () -> (), sym_name = "failedDynamicTypeVerifier"}> ({
    %0 = "unregistered_op"() : () -> !test.dynamic_singleton<f64>
    "func.return"() : () -> ()
  }) : () -> ()
}) : () -> ()

// -----
"builtin.module"() ({
  "func.func"() <{function_type = () -> (), sym_name = "failedDynamicTypeVerifier2"}> ({
    %0 = "unregistered_op"() : () -> !test.dynamic_pair<f64>
    "func.return"() : () -> ()
  }) : () -> ()
}) : () -> ()

// -----
"builtin.module"() ({
  "func.func"() <{function_type = () -> (), sym_name = "customTypeParserPrinter"}> ({
    %0 = "unregistered_op"() : () -> !test.dynamic_custom_assembly_format<f32 : f64>
    "func.return"() : () -> ()
  }) : () -> ()
}) : () -> ()

// -----
"builtin.module"() ({
  "func.func"() <{function_type = () -> (), sym_name = "succeededDynamicAttributeVerifier"}> ({
    "unregistered_op"() {test_attr = #test.dynamic_singleton} : () -> ()
    "unregistered_op"() {test_attr = #test.dynamic_pair<3 : i32, 5 : i32>} : () -> ()
    "unregistered_op"() {test_attr = #test.dynamic_pair<#test.dynamic_pair<3 : i32, 5 : i32>, f64>} : () -> ()
    "func.return"() : () -> ()
  }) : () -> ()
}) : () -> ()

// -----
"builtin.module"() ({
  "func.func"() <{function_type = () -> (), sym_name = "failedDynamicAttributeVerifier"}> ({
    "unregistered_op"() {test_attr = #test.dynamic_singleton<f64>} : () -> ()
    "func.return"() : () -> ()
  }) : () -> ()
}) : () -> ()

// -----
"builtin.module"() ({
  "func.func"() <{function_type = () -> (), sym_name = "failedDynamicAttributeVerifier2"}> ({
    "unregistered_op"() {test_attr = #test.dynamic_pair<f64>} : () -> ()
    "func.return"() : () -> ()
  }) : () -> ()
}) : () -> ()

// -----
"builtin.module"() ({
  "func.func"() <{function_type = () -> (), sym_name = "customAttributeParserPrinter"}> ({
    "unregistered_op"() {test_attr = #test.dynamic_custom_assembly_format<f32:f64>} : () -> ()
    "func.return"() : () -> ()
  }) : () -> ()
}) : () -> ()

// -----
"builtin.module"() ({
  "func.func"() <{function_type = (f32) -> (), sym_name = "succeededDynamicOpVerifier"}> ({
  ^bb0(%arg0: f32):
    "test.dynamic_generic"() : () -> ()
    %0 = "test.dynamic_generic"(%arg0) : (f32) -> f64
    %1:2 = "test.dynamic_one_operand_two_results"(%arg0) : (f32) -> (f64, f64)
    "func.return"() : () -> ()
  }) : () -> ()
}) : () -> ()

// -----
"builtin.module"() ({
  "func.func"() <{function_type = () -> (), sym_name = "failedDynamicOpVerifier"}> ({
    %0:2 = "test.dynamic_one_operand_two_results"() : () -> (f64, f64)
    "func.return"() : () -> ()
  }) : () -> ()
}) : () -> ()

// -----
"builtin.module"() ({
  "func.func"() <{function_type = (f32) -> (), sym_name = "failedDynamicOpVerifier2"}> ({
  ^bb0(%arg0: f32):
    "test.dynamic_one_operand_two_results"(%arg0) : (f32) -> ()
    "func.return"() : () -> ()
  }) : () -> ()
}) : () -> ()

// -----
"builtin.module"() ({
  "func.func"() <{function_type = () -> (), sym_name = "failedDynamicGenericOpNoTerminator"}> ({
    "test.dynamic_generic"() ({
    ^bb0:
    }) : () -> ()
    "func.return"() : () -> ()
  }) : () -> ()
}) : () -> ()

// -----
"builtin.module"() ({
  "func.func"() <{function_type = () -> (), sym_name = "dynamicTerminatorOp"}> ({
    "test.dynamic_generic"() ({
      "test.dynamic_terminator"() : () -> ()
    }) : () -> ()
    "func.return"() : () -> ()
  }) : () -> ()
}) : () -> ()

// -----
"builtin.module"() ({
  "func.func"() <{function_type = () -> (), sym_name = "failedDynamicTerminatorOp"}> ({
    "test.dynamic_generic"() ({
      "test.dynamic_terminator"() : () -> ()
      "test.dynamic_generic"() : () -> ()
    }) : () -> ()
    "func.return"() : () -> ()
  }) : () -> ()
}) : () -> ()

// -----
"builtin.module"() ({
  "func.func"() <{function_type = () -> (), sym_name = "dynamicNoTerminatorOp"}> ({
    "test.dynamic_noterminator"() ({
    ^bb0:
    }) : () -> ()
    "func.return"() : () -> ()
  }) : () -> ()
}) : () -> ()

// -----
"builtin.module"() ({
  "func.func"() <{function_type = () -> (), sym_name = "failedDynamicDialectOpVerifier"}> ({
    "test_dyn.one_result"() : () -> ()
    "func.return"() : () -> ()
  }) : () -> ()
}) : () -> ()

