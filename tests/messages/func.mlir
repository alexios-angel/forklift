// Functions, calls and symbols, most of them with a mistake.
func.func @f(%a: i32 {x.y = 1 : i32}, %b: f32) -> (i32 {x.z}, f32) attributes {a.b = "c", no_inline} {
  return %a, %b : i32, f32
}
func.func private @g(i32 {x.y}, f32) -> i32
func.func nested @"h i"() -> (() -> i32)
func.func public @j(%arg0: i32) -> (i32, i32) {
  %0 = func.call @g(%arg0, %1) : (i32, f32) -> i32
  %1 = "a.b"() : () -> f32
  %f = func.constant @g : (i32, f32) -> i32
  %f_0 = func.constant @g : (i32, f32) -> i32
  %2 = func.call_indirect %f(%0, %1) : (i32, f32) -> i32
  %3 = call_indirect %f_0(%0, %1) {x.y} : (i32, f32) -> i32
  return {x.y} %2, %3 : i32, i32
}
// -----
func.func @f(%a: i32, i32) {
  return
}
// -----
func.func @f(i32, %a: i32) {
  return
}
// -----
func.func private @f(...)
// -----
func.func private @f(i32, ...)
// -----
func.func @f(%a#0: i32)
// -----
func.func @f(%a i32)
// -----
func.func @f(%a: 7)
// -----
func.func @f(%a: i32
  )
return
// -----
func.func @f(%a: i32,)
// -----
func.func f()
// -----
func.func
  "f"()
// -----
func.func @f
// -----
func.func @f() ->
// -----
func.func @f() -> (i32
  }
// -----
func.func private @f() -> ()
func.func private @g() -> ((i32) -> i32)
func.func private @h() -> (i32) -> i32
// -----
func.func private @f() attributes {sym_name = "g"}
// -----
func.func private @f() attributes {sym_visibility = "public"}
// -----
func.func private @f() attributes {function_type = () -> ()}
// -----
func.func private @f() attributes {arg_attrs = []}
// -----
func.func private @f() attributes {arg_attrs = [{}]}
// -----
func.func private @f(i32) attributes {arg_attrs = [1]}
// -----
func.func private @f(i32 {a})
// -----
func.func private @f() -> (i32 {a})
// -----
func.func private @f(i32) attributes {arg_attrs = [{x.y}]}
// -----
func.func @f() {
}
// -----
func.func @f() {}
// -----
func.func private @f() attributes {x.y} {}
// -----
func.func @f(%a: i32) {
^b:
  return
}
// -----
func.func @f(%a: i32, %a: f32) {
  return
}
// -----
func.func @f() {
^b(%a: i32):
  return
}
// -----
func.func @f(%a: i32) {
  "a.b"() ({
  ^b(%a: i32):
  }) : () -> ()
  return
}
// -----
func.func @f()
// -----
func.func private @f() {
  return
}
func.func private @f()
// -----
func.func @f() {
  func.func private @g()
  return
}
// -----
"a.b"() ({
  func.func private @g()
  func.func private @g()
}) : () -> ()
// -----
"func.func"() ({}) {function_type = () -> ()} : () -> ()
// -----
"func.func"() ({}) {function_type = i32, sym_name = "f"} : () -> ()
// -----
"func.func"() ({}) {function_type = () -> (), sym_name = 1} : () -> ()
// -----
"func.func"() ({}) {function_type = () -> (), sym_name = "f", sym_visibility = 1} : () -> ()
// -----
"func.func"() ({}) {function_type = () -> (), sym_name = "f", sym_visibility = "open"} : () -> ()
// -----
"func.func"() ({
^b(%a: i32):
  "func.return"() : () -> ()
}) {function_type = () -> (), sym_name = "f"} : () -> ()
// -----
"func.func"() ({
^b(%a: i32):
  "func.return"() : () -> ()
}) {function_type = (f32) -> (), sym_name = "f"} : () -> ()
// -----
"func.func"() {function_type = () -> (), sym_name = "f"} : () -> ()
// -----
"func.func"() ({}, {}) {function_type = () -> (), sym_name = "f"} : () -> ()
// -----
func.func @f() -> i32 {
  return
}
// -----
func.func @f(%a: i32) {
  cf.br ^c
^b:
  return %a : i32
^c:
  return
}
// -----
func.func @f(%a: i32) -> f32 {
  return %a : i32
}
// -----
func.func @f(%a: i32) -> i32 {
  return %a : f32
}
// -----
func.func @f(%a: i32) -> i32 {
  "a.b"() ({
    func.return %a : i32
  }) : () -> ()
  return %a : i32
}
// -----
func.return
// -----
func.func @f() {
  call @g() : () -> ()
  return
}
// -----
"a.g"() {sym_name = "g"} : () -> ()
func.func @f() {
  call @g() : () -> ()
  return
}
// -----
func.func private @g(i32, f32) -> (i32, f32)
func.func @f(%a: i32) {
  call @g(%a) : (i32) -> ()
  return
}
// -----
func.func private @g(i32, f32) -> (i32, f32)
func.func @f(%a: i32) {
  call @g(%a, %a) : (i32, i32) -> ()
  return
}
// -----
func.func private @g(i32, f32) -> (i32, f32)
func.func @f(%a: i32, %b: f32) {
  call @g(%a, %b) : (i32, f32) -> ()
  return
}
// -----
func.func private @g(i32, f32) -> (i32, f32)
func.func @f(%a: i32, %b: f32) {
  call @g(%a, %b) : (i32, f32) -> (i32, i32)
  return
}
// -----
func.func @f() {
  call @g::@h() : () -> ()
  return
}
// -----
func.func @f() {
  %0 = func.constant @g : () -> ()
  return
}
// -----
func.func @f() {
  %0 = func.constant @f : (i32) -> ()
  return
}
// -----
func.func @f() {
  %0 = constant @f : i32
  return
}
// -----
func.func @f() {
  %f, %g = func.constant @f : () -> ()
  return
}
// -----
func.func @f(%a: () -> ()) {
  call_indirect %a(%a) : () -> ()
  return
}
// -----
func.func @f(%a: i32) {
  call_indirect %a() : i32
  return
}
// -----
func.func @f(%a: (i32) -> i32, %b: f32) {
  "func.call_indirect"(%a, %b) : ((i32) -> i32, f32) -> i32
  return
}
// -----
func.func @f(%a: (i32) -> i32, %b: i32) {
  "func.call_indirect"(%a, %b) : ((i32) -> i32, i32) -> f32
  return
}
// -----
module @m {
  func.func private @g()
  module {
    func.func @f() {
      call @g() : () -> ()
      return
    }
  }
}
// -----
module @a attributes {x.y} {
}
module @a {
}
// -----
module attributes {sym_visibility = "private"} {
}
// -----
module attributes {sym_visibility = 7} {
}
// -----
module @a attributes {sym_visibility = 7} {
}
// -----
module @a {
  module @b {
  ^c:
  }
}
// -----
"a.b"() ({
  module @a {
  }
}) : () -> ()
// -----
func.func @f() {
  module @a {
  }
  return
}
// -----
func.func @f() attributes {x} {
  return
}
