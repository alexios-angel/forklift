// the same
// -----
// the same
// -----
// the same
// -----
module {
  func.func @unnamed_region_has_wrong_number_of_blocks() {
    "test.sized_region_op"() ({
      "work"() : () -> ()
      "work"() : () -> ()
    }, {
      "work"() : () -> ()
      "work"() : () -> ()
    }) : () -> ()
    return
  }
}

// -----
// the same
