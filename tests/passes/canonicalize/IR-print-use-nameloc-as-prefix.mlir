module {
  func.func private @make_two_results() -> (index, index)
  func.func @test_multiple_results(%arg0: i1) {
    %0:2 = call @make_two_results() : () -> (index, index)
    %1:2 = call @make_two_results() : () -> (index, index)
    return
  }
}

