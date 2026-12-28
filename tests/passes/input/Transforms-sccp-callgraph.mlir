module {
  func.func nested @nested(%arg0: i32) -> i32 {
    return %arg0 : i32
  }
}

// -----
module {
  func.func @public(%arg0: i32) -> (i32, i32) {
    %c1_i32 = arith.constant 1 : i32
    return %c1_i32, %arg0 : i32, i32
  }
}

// -----
module {
  func.func @non_symbol_defining_callable() -> i32 {
    %0 = "test.functional_region_op"() ({
      %c1_i32 = arith.constant 1 : i32
      "test.return"(%c1_i32) : (i32) -> ()
    }) : () -> (() -> i32)
    %1 = call_indirect %0() : () -> i32
    return %1 : i32
  }
}

