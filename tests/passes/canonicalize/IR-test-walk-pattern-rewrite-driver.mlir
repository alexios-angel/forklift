module {
  func.func @inplace_update() {
    "test.any_attr_of_i32_str"() {attr = 0 : i32} : () -> ()
    "test.any_attr_of_i32_str"() {attr = 1 : i32} : () -> ()
    return
  }
}

// -----
module {
  func.func @add_no_fold() -> i32 {
    %c1_i32 = arith.constant 1 : i32
    return %c1_i32 : i32
  }
}

// -----
module {
  func.func @move_before(%arg0: i1) {
    scf.if %arg0 {
      "test.move_before_parent_op"() ({
        "test.any_attr_of_i32_str"() {attr = 0 : i32} : () -> ()
      }) : () -> ()
    }
    return
  }
}

// -----
module {
  func.func @move_after(%arg0: i1) {
    scf.if %arg0 {
      "test.move_after_parent_op"() ({
        "test.any_attr_of_i32_str"() {attr = 0 : i32} : () -> ()
      }) : () -> ()
    }
    return
  }
}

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
module {
  func.func @insert_just_after(%arg0: i1) {
    "test.clone_me"() ({
      "test.any_attr_of_i32_str"() {attr = 0 : i32} : () -> ()
    }) : () -> ()
    return
  }
}

// -----
module {
  func.func @replace_with_new_op() -> i32 {
    %0 = "test.replace_with_new_op"() : () -> i32
    %1 = arith.addi %0, %0 : i32
    return %1 : i32
  }
}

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

