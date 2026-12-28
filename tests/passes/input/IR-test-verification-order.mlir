module {
  func.func @verify_operand_type() {
    %c1 = arith.constant 1 : index
    "test.verifiers"(%c1) ({
      %c2 = arith.constant 2 : index
    }) : (index) -> ()
    return
  }
}

// -----
module {
  func.func @verify_nested_op_block_trait() {
    %c1_i32 = arith.constant 1 : i32
    "test.verifiers"(%c1_i32) ({
      %c2 = arith.constant 2 : index
      "test.verifiers"(%c2) : (index) -> ()
    }) : (i32) -> ()
    return
  }
}

// -----
module {
  func.func @verify_nested_op_operand() {
    %c1_i32 = arith.constant 1 : i32
    "test.verifiers"(%c1_i32) ({
      %c2 = arith.constant 2 : index
      "test.verifiers"(%c2) ({
        %c3 = arith.constant 3 : index
      }) : (index) -> ()
    }) : (i32) -> ()
    return
  }
}

// -----
module {
  func.func @verify_nested_isolated_above() {
    %c1_i32 = arith.constant 1 : i32
    "test.verifiers"(%c1_i32) ({
      %c2_i32 = arith.constant 2 : i32
      "test.verifiers"(%c2_i32) ({
        %c3 = arith.constant 3 : index
      }) : (i32) -> ()
    }) : (i32) -> ()
    return
  }
}

