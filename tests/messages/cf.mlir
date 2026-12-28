// Jumps between blocks and poison, most of them with a mistake.
func.func @f(%a: i1, %b: i32, %c: f32) {
  cf.br ^a(%b, %c : i32, f32)
^a(%0: i32, %1: f32):
  cf.cond_br %a, ^b, ^c {x.y}
^b:
  cf.cond_br %a weights([1, 2]), ^d(%b : i32), ^d(%0 : i32)
^c:
  cf.switch %b : i32, [
    default: ^b,
    1: ^d(%b : i32),
    -1: ^b,
    4294967297: ^e
  ] {x.y}
^d(%2: i32):
  cf.assert %a, "a \22b\22" {x.y}
  cf.switch %b : i32, [
    default: ^d(%2 : i32)
  ]
^e:
  %3 = ub.poison : i32
  %4 = ub.poison {x.y} <#ub.poison> : vector<2xi32>
  ub.unreachable
}
// -----
func.func @f(%a: index) {
^a:
  cf.switch %a : index, [
    default: ^b
  ]
^b:
  return
}
// -----
func.func @f(%a: i8) {
  cf.switch %a : i8, [
    default: ^b,
    true: ^b,
    0x7f: ^b,
    18446744073709551616: ^b
  ]
^b:
  return
}
// -----
func.func @f(%a: i8) {
  cf.switch %a : i8, [
    default: ^b,
    - : ^b
  ]
^b:
  return
}
// -----
func.func @f(%a: i8) {
  cf.switch %a : i8, [
    default ^b
  ]
^b:
  return
}
// -----
func.func @f(%a: i8) {
  cf.switch %a : i8, [
    default: b
  ]
^b:
  return
}
// -----
func.func @f(%a: i8) {
  cf.switch %a : i8, [
    default: ^b(%a)
  ]
^b:
  return
}
// -----
func.func @f(%a: i8) {
  cf.switch %a : i8, [
    default: ^b(%a : i8, i8)
  ]
^b:
  return
}
// -----
func.func @f(%a: i8) {
  cf.switch %a : i8, [
    default: ^b(%a : i8)
  ]
^b:
  return
}
// -----
func.func @f(%a: i8) {
  cf.switch %a : i8, [
    default: ^b,
    1: ^c(%a : i8)
  ]
^b:
  return
^c(%b: i32):
  return
}
// -----
func.func @f(%a: i8) {
  "cf.switch"(%a)[^b, ^b] {case_operand_segments = array<i32: 0>, case_values = dense<1> : vector<1xi32>, operandSegmentSizes = array<i32: 1, 0, 0>} : (i8) -> ()
^b:
  return
}
// -----
func.func @f(%a: i8) {
  "cf.switch"(%a)[^b, ^b] {case_operand_segments = array<i32: 0>, case_values = dense<1> : vector<2xi8>, operandSegmentSizes = array<i32: 1, 0, 0>} : (i8) -> ()
^b:
  return
}
// -----
func.func @f(%a: i8) {
  "cf.switch"(%a)[^b, ^b] {case_operand_segments = array<i32: 1>, case_values = dense<1> : vector<1xi8>, operandSegmentSizes = array<i32: 1, 0, 0>} : (i8) -> ()
^b:
  return
}
// -----
func.func @f(%a: i8) {
  "cf.switch"(%a)[^b, ^b, ^b] {case_operand_segments = array<i32: 0, 0>, case_values = dense<1> : vector<2xi8>, operandSegmentSizes = array<i32: 1, 0, 0>} : (i8) -> ()
^b:
  return
}
// -----
func.func @f(%a: i8) {
  cf.br ^b
^b(%b: i8):
  return
}
// -----
func.func @f(%a: i8) {
  cf.br ^b(%a : i8)
^b:
  return
}
// -----
func.func @f(%a: i8) {
  cf.br ^b(%a : i8)
^b(%b: i32):
  return
}
// -----
func.func @f(%a: i8) {
  cf.cond_br %a, ^b, ^b
^b:
  return
}
// -----
func.func @f(%a: i1) {
  cf.cond_br %a, ^b, ^c(%a : i1)
^b:
  return
^c:
  return
}
// -----
func.func @f(%a: i1) {
  cf.cond_br %a weights([1]), ^b, ^b
^b:
  return
}
// -----
func.func @f(%a: i1) {
  cf.cond_br %a weights([0, 0]), ^b, ^b
^b:
  return
}
// -----
func.func @f(%a: i1) {
  cf.cond_br %a weights([]), ^b, ^b
^b:
  return
}
// -----
func.func @f(%a: i1) {
  cf.cond_br %a weights(1), ^b, ^b
^b:
  return
}
// -----
func.func @f(%a: i1) {
  "cf.cond_br"(%a)[^b] {operandSegmentSizes = array<i32: 1, 0, 0>} : (i1) -> ()
^b:
  return
}
// -----
func.func @f(%a: i1) {
  cf.assert %a, 7
  return
}
// -----
func.func @f(%a: i8) {
  cf.assert %a, "x"
  return
}
// -----
func.func @f() {
  cf.assert "x"
  return
}
// -----
func.func @f() {
  %0 = ub.poison <7> : i8
  return
}
// -----
func.func @f() {
  %0 = "ub.poison"() {value = 7} : () -> i8
  return
}
// -----
func.func @f() {
  %0 = "ub.poison"() : () -> i8
  %1 = "ub.poison"() {value = #ub.poison} : () -> i8
  return
}
// -----
func.func @f() {
  ub.unreachable
  return
}
// -----
func.func @f(%a: i1) {
  cf.assert %a, "x" {msg = "y"}
  return
}
// -----
func.func @f(%a: i1) {
  cf.assert %a, "x" {msg = 1}
  return
}
// -----
func.func @f(%a: i1) {
  cf.cond_br %a weights(#x.y), ^b, ^b
^b:
  return
}
// -----
func.func @f(%a: i1) {
  cf.cond_br %a weights([1, 2, 3]), ^b, ^b
^b:
  return
}
// -----
func.func @f(%a: i1) {
  cf.cond_br %a weights([a]), ^b, ^b
^b:
  return
}
// -----
func.func @f(%a: i1) {
  cf.assert %a, @x
  return
}
// -----
func.func @f(%a: i1) {
  cf.assert %a, ["a"]
  return
}
// -----
func.func @f(%a: i1) {
  cf.assert %a, x
  return
}
// -----
func.func @a(%flag : i32, %x : i64) {
  "cf.switch"(%flag, %x)[^bb1, ^bb2] <{case_values = dense<42> : vector<1xi64>, case_operand_segments = array<i32: 0>, operandSegmentSizes = array<i32: 1, 1, 0>}> : (i32, i64) -> ()
^bb1:
  return
^bb2:
  return
}
