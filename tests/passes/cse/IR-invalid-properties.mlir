module {
  func.func @wrong_string_prop_type() {
    "test.with_properties"() <{b = "foo", c = 32 : i64}> : () -> ()
    return
  }
}

// -----
module {
  func.func @wrong_bool_prop_type() {
    "test.with_properties"() <{b = "foo", flag = "bar"}> : () -> ()
    return
  }
}

// -----
module {
  func.func @wrong_integer_prop_type() {
    "test.with_properties"() <{a = "bar", b = "foo"}> : () -> ()
    return
  }
}

// -----
module {
  func.func @wrong_dense_i64_array_prop_type() {
    "test.with_properties"() <{array = array<i32: 1, 2, 3, 4>, b = "foo"}> : () -> ()
    return
  }
}

// -----
module {
  func.func @wrong_dense_i32_array_prop_type() {
    "test.with_properties"() <{array32 = array<i64: 5, 6>, b = "foo"}> : () -> ()
    return
  }
}

// -----
module {
  func.func @valid_all_properties() {
    "test.with_properties"() <{a = 32 : i64, array = array<i64: 1, 2, 3, 4>, array32 = array<i32: 5, 6>, b = "foo", c = "bar", flag = true}> : () -> ()
    return
  }
}

