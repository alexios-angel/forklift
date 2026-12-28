module {
  func.func @foo() {
    %0 = "test.foo"() : () -> i32
    cf.br ^bb1
  ^bb1:  // 2 preds: ^bb0, ^bb1
    "test.use"(%0) : (i32) -> ()
    cf.br ^bb1
  }
}

