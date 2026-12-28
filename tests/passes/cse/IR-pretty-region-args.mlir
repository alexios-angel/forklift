module {
  func.func @custom_region_names() {
    "test.polyfor"() ({
    ^bb0(%arg0: index, %arg1: index, %arg2: index):
      "foo"() : () -> ()
    }) {arg_names = ["i", "j", "k"]} : () -> ()
    return
  }
}

// -----
module {
  func.func @weird_names() {
    "test.polyfor"() ({
    ^bb0(%arg0: i32, %arg1: i32, %arg2: index):
      %0 = "foo"() : () -> i32
    }) {arg_names = ["a .^x", "0"]} : () -> ()
    return
  }
}

