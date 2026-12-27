"builtin.module"() ({
  "func.func"() <{function_type = () -> (), sym_name = "result_name_from_op_asm_type_interface"}> ({
    %0 = "test.result_name_from_type"() : () -> !test.op_asm_type_interface
    "func.return"() : () -> ()
  }) : () -> ()
}) : () -> ()

// -----
"builtin.module"() ({
  "func.func"() <{function_type = () -> (), sym_name = "result_name_from_op_asm_type_interface_asmprinter"}> ({
    %0 = "test.result_name_from_type_interface"() : () -> !test.op_asm_type_interface
    "func.return"() : () -> ()
  }) : () -> ()
}) : () -> ()

// -----
"builtin.module"() ({
  "func.func"() <{function_type = () -> (), sym_name = "result_name_from_op_asm_type_interface_not_all"}> ({
    %0:2 = "test.result_name_from_type_interface"() : () -> (!test.op_asm_type_interface, i1)
    "func.return"() : () -> ()
  }) : () -> ()
}) : () -> ()

// -----
"builtin.module"() ({
  "func.func"() <{function_type = () -> (), sym_name = "alias_from_op_asm_type_interface"}> ({
    %0 = "test.result_name_from_type"() : () -> !test.op_asm_type_interface
    "func.return"() : () -> ()
  }) : () -> ()
}) : () -> ()

// -----
"builtin.module"() ({
  "func.func"() <{function_type = () -> (), sym_name = "alias_from_op_asm_type_interface_tablegen_default"}> ({
    %0 = "test.result_name_from_type"() : () -> !test.op_asm_type_interface_tablegen_default
    "func.return"() : () -> ()
  }) : () -> ()
}) : () -> ()

// -----
"builtin.module"() ({
  "func.func"() <{function_type = () -> (), sym_name = "test_op_asm_attr_interface"}> ({
    %0 = "test.result_name_from_type"() {attr = #test.op_asm_attr_interface<value = "test">} : () -> !test.op_asm_type_interface
    "func.return"() : () -> ()
  }) : () -> ()
}) : () -> ()

// -----
"builtin.module"() ({
  "func.func"() <{function_type = () -> (), sym_name = "test_op_asm_attr_interface"}> ({
    %0 = "test.result_name_from_type"() {attr = #test.op_asm_attr_interface_tablegen_default<value = "test">} : () -> !test.op_asm_type_interface
    "func.return"() : () -> ()
  }) : () -> ()
}) : () -> ()

