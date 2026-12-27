"builtin.module"() ({
  "func.func"() <{function_type = () -> (), sym_name = "test_undo_region_inline"}> ({
    "test.region"() ({
    ^bb0(%arg0: i64):
      "cf.br"(%arg0)[^bb1] : (i64) -> ()
    ^bb1(%0: i64):  // pred: ^bb0
      "test.invalid"(%0) : (i64) -> ()
    }) : () -> ()
    "test.return"() : () -> ()
  }) : () -> ()
}) : () -> ()

// -----
"builtin.module"() ({
  "func.func"() <{function_type = () -> (), sym_name = "test_undo_block_erase"}> ({
    "test.region"() ({
    ^bb0(%arg0: i64):
      "cf.br"(%arg0)[^bb2] : (i64) -> ()
    ^bb1(%0: i64):  // pred: ^bb2
      "test.invalid"(%0) : (i64) -> ()
    ^bb2(%1: i64):  // pred: ^bb0
      "cf.br"(%1)[^bb1] : (i64) -> ()
    }) {legalizer.erase_old_blocks, legalizer.should_clone} : () -> ()
    "test.return"() : () -> ()
  }) : () -> ()
}) : () -> ()

