module {
  func.func private @callee() -> memref<1xf32>
  func.func @call_basic() {
    %0 = call @callee() : () -> memref<1xf32>
    "test.sink"(%0) : (memref<1xf32>) -> ()
    return
  }
}

// -----
module {
  func.func private @callee() -> (memref<1xf32>, memref<2xf32>)
  func.func @call_multiple_result() {
    %0:2 = call @callee() : () -> (memref<1xf32>, memref<2xf32>)
    "test.sink"(%0#0, %0#1) : (memref<1xf32>, memref<2xf32>) -> ()
  }
}

// -----
module {
  func.func private @callee() -> (i1, memref<1xf32>, i32)
  func.func @call_non_memref_result() {
    %0:3 = call @callee() : () -> (i1, memref<1xf32>, i32)
    "test.sink"(%0#0, %0#1, %0#2) : (i1, memref<1xf32>, i32) -> ()
  }
}

