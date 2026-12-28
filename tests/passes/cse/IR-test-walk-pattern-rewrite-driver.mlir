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
    %0 = arith.addi %arg0, %arg0 : i1
    return
  }
}

// -----
// the same
// -----
// the same
// -----
// the same
// -----
// the same
