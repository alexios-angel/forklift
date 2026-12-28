// the same
// -----
// the same
// -----
// the same
// -----
// the same
// -----
module {
  func.func @move_forward_and_revisit(%arg0: i1) {
    scf.if %arg0 {
      "test.move_after_parent_op"() ({
        "test.any_attr_of_i32_str"() {attr = 0 : i32} : () -> ()
      }) {advance = 1 : i32} : () -> ()
    }
    return
  }
}

// -----
// the same
// -----
// the same
// -----
module {
  func.func @erase_nested_block() -> i32 {
    %0 = "test.erase_first_block"() ({
      "foo.foo"() : () -> ()
    }) : () -> i32
    return %0 : i32
  }
}

// -----
module {
  func.func @unreachable_replace_with_new_op() {
    "test.br"()[^bb1] : () -> ()
  ^bb1:  // pred: ^bb0
    %0 = "test.replace_with_new_op"() : () -> i32
    "test.br"()[^bb2] : () -> ()
  ^bb2:  // pred: ^bb1
    %1 = "test.replace_with_new_op"() : () -> i32
    return
  }
}

