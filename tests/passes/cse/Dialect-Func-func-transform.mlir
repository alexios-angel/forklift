module {
  func.func private @third()
  func.func @basic_cast_and_call() {
    "test.foo"() : () -> ()
    return
  }
}

// -----
module {
  func.func private @third()
  func.func @second() {
    "test.bar"() : () -> ()
    return
  }
}

// -----
module {
  func.func private @second(index) -> i32
  func.func @non_empty_arg_and_out(%arg0: index) -> i32 {
    %0 = "test.foo"(%arg0) : (index) -> index
    %1 = "test.bar"(%0) : (index) -> i32
    return %1 : i32
  }
}

// -----
module {
  func.func private @second(index, index) -> (index, index)
  func.func @multi_arg_and_result(%arg0: index) -> (index, index) {
    %0 = "test.foo"(%arg0) : (index) -> index
    %1 = "test.bar"(%0) : (index) -> index
    %2 = "test.bar"(%0) : (index) -> index
    return %1, %2 : index, index
  }
}

// -----
module {
  func.func private @second(index)
  func.func @nested_call() {
    %0 = "test.arg"() : () -> index
    "test.foo"() ({
      "test.bar"(%0) : (index) -> ()
    }) : () -> ()
  }
}

