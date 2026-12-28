module {
  func.func @test_undo_region_inline() {
    "test.region"() ({
    ^bb0(%arg0: i64):
      cf.br ^bb1(%arg0 : i64)
    ^bb1(%0: i64):  // pred: ^bb0
      "test.invalid"(%0) : (i64) -> ()
    }) : () -> ()
    "test.return"() : () -> ()
  }
}

// -----
module {
  func.func @test_undo_block_erase() {
    "test.region"() ({
    ^bb0(%arg0: i64):
      cf.br ^bb2(%arg0 : i64)
    ^bb1(%0: i64):  // pred: ^bb2
      "test.invalid"(%0) : (i64) -> ()
    ^bb2(%1: i64):  // pred: ^bb0
      cf.br ^bb1(%1 : i64)
    }) {legalizer.erase_old_blocks, legalizer.should_clone} : () -> ()
    "test.return"() : () -> ()
  }
}

