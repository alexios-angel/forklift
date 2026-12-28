module {
  func.func @test_undo_region_inline() {
    "test.region"() ({
    ^bb0(%arg0: i64):
      "test.invalid"(%arg0) : (i64) -> ()
    }) : () -> ()
    "test.return"() : () -> ()
  }
}

// -----
module {
  func.func @test_undo_block_erase() {
    "test.region"() ({
    ^bb0(%arg0: i64):
      "test.invalid"(%arg0) : (i64) -> ()
    }) {legalizer.erase_old_blocks, legalizer.should_clone} : () -> ()
    "test.return"() : () -> ()
  }
}

