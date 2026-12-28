#loc = loc("foo")
#loc1 = loc("mysource.cc":10:8)
#loc2 = loc("mysource.cc":10:0)
#loc3 = loc("mysource.cc":10:8 to :12)
#loc4 = loc("mysource.cc":10:8 to 12:4)
#loc5 = loc(callsite(#loc at #loc1))
module {
  func.func private @loc_attr(i1 {foo.loc_attr = #loc5})
  func.func private @filelocrange_attr1(i1 {foo.loc_attr = #loc2})
  func.func private @filelocrange_attr2(i1 {foo.loc_attr = #loc1})
  func.func private @filelocrange_attr3(i1 {foo.loc_attr = #loc3})
  func.func private @filelocrange_attr4(i1 {foo.loc_attr = #loc4})
  func.func @escape_strings() {
    "foo"() : () -> ()
    "foo"() : () -> ()
    "foo"() : () -> ()
    return
  }
}

// -----
#loc = loc("foo")
#loc1 = loc("mysource.cc":10:8)
#loc2 = loc("mysource.cc":10:0)
#loc3 = loc("mysource.cc":10:8 to :12)
#loc4 = loc("mysource.cc":10:8 to 12:4)
#loc5 = loc(callsite(#loc at #loc1))
module {
  func.func private @loc_attr(i1 {foo.loc_attr = #loc5})
  func.func private @filelocrange_attr1(i1 {foo.loc_attr = #loc2})
  func.func private @filelocrange_attr2(i1 {foo.loc_attr = #loc1})
  func.func private @filelocrange_attr3(i1 {foo.loc_attr = #loc3})
  func.func private @filelocrange_attr4(i1 {foo.loc_attr = #loc4})
  func.func @argLocs(%arg0: i32, %arg1: i64) {
    return
  }
}

// -----
#loc = loc("foo")
#loc1 = loc("mysource.cc":10:8)
#loc2 = loc("mysource.cc":10:0)
#loc3 = loc("mysource.cc":10:8 to :12)
#loc4 = loc("mysource.cc":10:8 to 12:4)
#loc5 = loc(callsite(#loc at #loc1))
module {
  func.func private @loc_attr(i1 {foo.loc_attr = #loc5})
  func.func private @filelocrange_attr1(i1 {foo.loc_attr = #loc2})
  func.func private @filelocrange_attr2(i1 {foo.loc_attr = #loc1})
  func.func private @filelocrange_attr3(i1 {foo.loc_attr = #loc3})
  func.func private @filelocrange_attr4(i1 {foo.loc_attr = #loc4})
  func.func @location_name_child_is_name() {
    return
  }
}

