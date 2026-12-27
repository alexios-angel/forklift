"builtin.module"() ({
  "func.func"() <{function_type = () -> (), sym_name = "verify_operand_type"}> ({
    %0 = "arith.constant"() <{value = 1 : index}> : () -> index
    "test.verifiers"(%0) ({
      %1 = "arith.constant"() <{value = 2 : index}> : () -> index
    }) : (index) -> ()
    "func.return"() : () -> ()
  }) : () -> ()
}) : () -> ()

// -----
"builtin.module"() ({
  "func.func"() <{function_type = () -> (), sym_name = "verify_nested_op_block_trait"}> ({
    %0 = "arith.constant"() <{value = 1 : i32}> : () -> i32
    "test.verifiers"(%0) ({
      %1 = "arith.constant"() <{value = 2 : index}> : () -> index
      "test.verifiers"(%1) : (index) -> ()
    }) : (i32) -> ()
    "func.return"() : () -> ()
  }) : () -> ()
}) : () -> ()

// -----
"builtin.module"() ({
  "func.func"() <{function_type = () -> (), sym_name = "verify_nested_op_operand"}> ({
    %0 = "arith.constant"() <{value = 1 : i32}> : () -> i32
    "test.verifiers"(%0) ({
      %1 = "arith.constant"() <{value = 2 : index}> : () -> index
      "test.verifiers"(%1) ({
        %2 = "arith.constant"() <{value = 3 : index}> : () -> index
      }) : (index) -> ()
    }) : (i32) -> ()
    "func.return"() : () -> ()
  }) : () -> ()
}) : () -> ()

// -----
"builtin.module"() ({
  "func.func"() <{function_type = () -> (), sym_name = "verify_nested_isolated_above"}> ({
    %0 = "arith.constant"() <{value = 1 : i32}> : () -> i32
    "test.verifiers"(%0) ({
      %1 = "arith.constant"() <{value = 2 : i32}> : () -> i32
      "test.verifiers"(%1) ({
        %2 = "arith.constant"() <{value = 3 : index}> : () -> index
      }) : (i32) -> ()
    }) : (i32) -> ()
    "func.return"() : () -> ()
  }) : () -> ()
}) : () -> ()

