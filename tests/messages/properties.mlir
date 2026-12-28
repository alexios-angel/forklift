// Attributes and properties of declared operations, most of them wrong.
func.func @f(%a: i1) {
"cf.assert"(%a) <{msg = 1}> : (i1) -> ()
  return
}
// -----
func.func @f(%a: i1) {
"cf.assert"(%a) <{msg = "a", x = 1}> : (i1) -> ()
  return
}
// -----
func.func @f(%a: i1) {
"cf.assert"(%a) <{msg = "a"}> {x.y, msg = "b", z = 1} : (i1) -> ()
  return
}
// -----
func.func @f(%a: i1) {
"cf.assert"(%a) <{msg = "a"}> {msg = 1} : (i1) -> ()
  return
}
// -----
func.func @f(%a: i1) {
"cf.assert"(%a) {msg = 1} : (i1) -> ()
  return
}
// -----
func.func @f(%a: i1) {
"cf.assert"(%a) <1> : (i1) -> ()
  return
}
// -----
func.func @f(%a: i1) {
"cf.assert"(%a) <{}> : (i1) -> ()
  return
}
// -----
func.func @f(%a: i1) {
"cf.assert"(%a) <{msg}> : (i1) -> ()
  return
}
// -----
func.func @f(%a: i1) {
"cf.assert"(%a) <{msg = "a" : i32}> : (i1) -> ()
  return
}
// -----
func.func @f(%a: i1) {
"x.y"() <1> : () -> ()
  return
}
// -----
func.func @f(%a: i1) {
"x.y"() <{a = 1}> {a = 2} : () -> ()
  return
}
// -----
func.func @f(%a: i1) {
"cf.cond_br"(%a)[^b, ^b] <{operandSegmentSizes = array<i32: 1, 0, 0>, branch_weights = 1}> : (i1) -> ()
^b:
  return
}
// -----
func.func @f(%a: i1) {
"cf.cond_br"(%a)[^b, ^b] <{operandSegmentSizes = array<i32: 1, 0, 0>, branch_weights = array<i64: 1, 2>}> : (i1) -> ()
^b:
  return
}
// -----
func.func @f(%a: i1) {
"cf.cond_br"(%a)[^b, ^b] {operandSegmentSizes = array<i32: 1, 0, 0>, branch_weights = array<i64: 1, 2>} : (i1) -> ()
^b:
  return
}
// -----
func.func @f(%a: i1) {
"cf.cond_br"(%a)[^b, ^b] <{operandSegmentSizes = array<i32: 1, 0>}> : (i1) -> ()
^b:
  return
}
// -----
func.func @f(%a: i1) {
"cf.cond_br"(%a)[^b, ^b] <{operandSegmentSizes = array<i64: 1, 0, 0>}> : (i1) -> ()
^b:
  return
}
// -----
func.func @f(%a: i1) {
"cf.cond_br"(%a)[^b, ^b] <{operandSegmentSizes = 1}> : (i1) -> ()
^b:
  return
}
// -----
func.func @f(%a: i1) {
"cf.cond_br"(%a)[^b, ^b] <{operandSegmentSizes = dense<[1, 0, 0]> : vector<3xi32>}> : (i1) -> ()
^b:
  return
}
// -----
func.func @f(%a: i1) {
"cf.cond_br"(%a)[^b, ^b] <{operand_segment_sizes = array<i32: 1, 0, 0>}> : (i1) -> ()
^b:
  return
}
// -----
func.func @f(%a: i1) {
"cf.cond_br"(%a)[^b, ^b] {operandSegmentSizes = array<i32: 1, 0>} : (i1) -> ()
^b:
  return
}
// -----
func.func @f(%a: i1) {
"cf.cond_br"(%a)[^b, ^b] {operandSegmentSizes = array<i32: 1, 1, 0>} : (i1) -> ()
^b:
  return
}
// -----
func.func @f(%a: i1) {
"cf.cond_br"(%a)[^b, ^b] {operandSegmentSizes = array<i32: 1, -1, 0>} : (i1) -> ()
^b:
  return
}
// -----
func.func @f(%a: i1) {
"cf.cond_br"(%a)[^b, ^b] {operandSegmentSizes = array<i32: 0, 1, 0>} : (i1) -> ()
^b:
  return
}
// -----
func.func @f(%a: i1) {
"cf.cond_br"(%a)[^b, ^b] : (i1) -> ()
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
"cf.cond_br"(%a)[^b, ^b] {operandSegmentSizes = array<i32: 1, 0, 0>, x.y, y = 1} : (i1) -> ()
^b:
  return
}
// -----
func.func @f(%a: i1) {
"cf.br"(%a)[^b] <{a = 1}> : (i1) -> ()
^b(%b: i1):
  return
}
// -----
func.func @f(%a: i1) {
"cf.br"(%a)[^b] <1> : (i1) -> ()
^b(%b: i1):
  return
}
// -----
func.func @f(%a: i1) {
"cf.br"(%a)[^b] <{}> {a = 1} : (i1) -> ()
^b(%b: i1):
  return
}
// -----
func.func @f(%a: i1) {
"cf.cond_br"(%a)[^b, ^b] : i32
^b:
  return
}
// -----
func.func @f(%a: i1) {
"cf.cond_br"(%a)[^b, ^b] : (i32) -> ()
^b:
  return
}
// -----
func.func @f(%a: i1) {
"cf.cond_br"(%a)[^b, ^b] <{operandSegmentSizes = array<i32: 1, 0, 0>, branch_weights = array<i32: 1, 2>, branch_weights = array<i32: 1, 2>}> : (i1) -> ()
^b:
  return
}
// -----
func.func @f(%a: i1) {
cf.cond_br %a weights([1, 2147483648]), ^b, ^b
^b:
  return
}
// -----
func.func @f(%a: i1) {
cf.cond_br %a weights([1, -2147483648]), ^b, ^b
^b:
  return
}
// -----
func.func @f(%a: i1) {
cf.cond_br %a weights([1, -2147483649]), ^b, ^b
^b:
  return
}
// -----
func.func @f(%a: i1) {
cf.cond_br %a weights([1, true]), ^b, ^b
^b:
  return
}
// -----
func.func @f(%a: i1) {
cf.cond_br %a weights([1, 0xff]), ^b, ^b
^b:
  return
}
// -----
func.func @f(%a: i1) {
cf.cond_br %a weights([1, 2 3]), ^b, ^b
^b:
  return
}
// -----
func.func @f(%a: i1) {
cf.cond_br %a weights([1, 2.0]), ^b, ^b
^b:
  return
}
// -----
func.func @f(%a: i1) {
cf.cond_br %a weights([1, -a]), ^b, ^b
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
cf.cond_br %a weights([1, 2
^b:
  return
}
