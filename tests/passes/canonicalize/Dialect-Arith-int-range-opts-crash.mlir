module {
  func.func @repro_crash() -> !test.i32 {
    %c1_i32 = arith.constant 1 : i32
    %0 = "test.region_type_changer"(%c1_i32) ({
    ^bb0(%arg0: i32):
      "test.types_compat_yield"(%arg0) : (i32) -> ()
    }) : (i32) -> !test.i32
    return %0 : !test.i32
  }
}

