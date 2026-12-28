module {
  func.func @test_enum_attr_roundtrip() {
    "test.op"() {value = #test<enum first>} : () -> ()
    "test.op"() {value = #test<enum second>} : () -> ()
    "test.op"() {value = #test<enum third>} : () -> ()
    return
  }
}

