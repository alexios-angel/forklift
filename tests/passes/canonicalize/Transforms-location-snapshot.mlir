module {
  func.func @function() -> i32 {
    %0 = "foo"() : () -> i32
    return %0 : i32
  }
}

// -----
module {
  func.func @function2() -> i32 {
    %0 = "foo"() : () -> i32
    return %0 : i32
  }
}

