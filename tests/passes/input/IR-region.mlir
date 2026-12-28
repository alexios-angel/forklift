module {
  func.func @correct_number_of_regions() {
    "test.two_region_op"() ({
      "work"() : () -> ()
    }, {
      "work"() : () -> ()
    }) : () -> ()
    return
  }
}

// -----
module {
  func.func @missing_regions() {
    "test.two_region_op"() ({
      "work"() : () -> ()
    }) : () -> ()
    return
  }
}

// -----
module {
  func.func @extra_regions() {
    "test.two_region_op"() ({
      "work"() : () -> ()
    }, {
      "work"() : () -> ()
    }, {
      "work"() : () -> ()
    }) : () -> ()
    return
  }
}

// -----
module {
  func.func @unnamed_region_has_wrong_number_of_blocks() {
    "test.sized_region_op"() ({
      "work"() : () -> ()
      cf.br ^bb1
    ^bb1:  // pred: ^bb0
      "work"() : () -> ()
    }, {
      "work"() : () -> ()
      cf.br ^bb1
    ^bb1:  // pred: ^bb0
      "work"() : () -> ()
    }) : () -> ()
    return
  }
}

// -----
module {
  func.func @named_region_has_wrong_number_of_blocks() {
    "test.sized_region_op"() ({
      "work"() : () -> ()
    }, {
      "work"() : () -> ()
    }) : () -> ()
    return
  }
}

