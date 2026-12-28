module {
  func.func @succeededDynamicTypeVerifier() {
    %0 = "unregistered_op"() : () -> !test.dynamic_singleton
    %1 = "unregistered_op"() : () -> !test.dynamic_pair<i32, f64>
    %2 = "unregistered_op"() : () -> !test.dynamic_pair<!test.dynamic_pair<i32, f64>, !test.dynamic_singleton>
    return
  }
}

// -----
module {
  func.func @failedDynamicTypeVerifier() {
    %0 = "unregistered_op"() : () -> !test.dynamic_singleton<f64>
    return
  }
}

// -----
module {
  func.func @failedDynamicTypeVerifier2() {
    %0 = "unregistered_op"() : () -> !test.dynamic_pair<f64>
    return
  }
}

// -----
module {
  func.func @customTypeParserPrinter() {
    %0 = "unregistered_op"() : () -> !test.dynamic_custom_assembly_format<f32 : f64>
    return
  }
}

// -----
module {
  func.func @succeededDynamicAttributeVerifier() {
    "unregistered_op"() {test_attr = #test.dynamic_singleton} : () -> ()
    "unregistered_op"() {test_attr = #test.dynamic_pair<3 : i32, 5 : i32>} : () -> ()
    "unregistered_op"() {test_attr = #test.dynamic_pair<#test.dynamic_pair<3 : i32, 5 : i32>, f64>} : () -> ()
    return
  }
}

// -----
module {
  func.func @failedDynamicAttributeVerifier() {
    "unregistered_op"() {test_attr = #test.dynamic_singleton<f64>} : () -> ()
    return
  }
}

// -----
module {
  func.func @failedDynamicAttributeVerifier2() {
    "unregistered_op"() {test_attr = #test.dynamic_pair<f64>} : () -> ()
    return
  }
}

// -----
module {
  func.func @customAttributeParserPrinter() {
    "unregistered_op"() {test_attr = #test.dynamic_custom_assembly_format<f32:f64>} : () -> ()
    return
  }
}

// -----
module {
  func.func @succeededDynamicOpVerifier(%arg0: f32) {
    "test.dynamic_generic"() : () -> ()
    %0 = "test.dynamic_generic"(%arg0) : (f32) -> f64
    %1:2 = "test.dynamic_one_operand_two_results"(%arg0) : (f32) -> (f64, f64)
    return
  }
}

// -----
module {
  func.func @failedDynamicOpVerifier() {
    %0:2 = "test.dynamic_one_operand_two_results"() : () -> (f64, f64)
    return
  }
}

// -----
module {
  func.func @failedDynamicOpVerifier2(%arg0: f32) {
    "test.dynamic_one_operand_two_results"(%arg0) : (f32) -> ()
    return
  }
}

// -----
module {
  func.func @failedDynamicGenericOpNoTerminator() {
    "test.dynamic_generic"() ({
    ^bb0:
    }) : () -> ()
    return
  }
}

// -----
module {
  func.func @dynamicTerminatorOp() {
    "test.dynamic_generic"() ({
      "test.dynamic_terminator"() : () -> ()
    }) : () -> ()
    return
  }
}

// -----
module {
  func.func @failedDynamicTerminatorOp() {
    "test.dynamic_generic"() ({
      "test.dynamic_terminator"() : () -> ()
      "test.dynamic_generic"() : () -> ()
    }) : () -> ()
    return
  }
}

// -----
module {
  func.func @dynamicNoTerminatorOp() {
    "test.dynamic_noterminator"() ({
    ^bb0:
    }) : () -> ()
    return
  }
}

// -----
module {
  func.func @failedDynamicDialectOpVerifier() {
    "test_dyn.one_result"() : () -> ()
    return
  }
}

