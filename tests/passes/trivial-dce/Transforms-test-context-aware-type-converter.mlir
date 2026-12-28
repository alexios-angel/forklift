// the same
// -----
// the same
// -----
module {
  func.func @convert_block_arguments(%arg0: index, %arg1: index, %arg2: index) attributes {increment = 1 : i64} {
    %0 = "test.context_op"() : () -> i37
    return
  }
}

