func.func @a(%a: i32) {
  %0 = arith.extui %a : i32 to i32
  return
}
// -----
func.func @b(%a: f32) {
  %0 = arith.convertf %a : f32 to f32
  return
}
// -----
func.func @b2(%a: f32) {
  %0 = arith.convertf %a : f32 to f64
  return
}
// -----
func.func @c(%a: f32, %b: f64) {
  %0 = arith.scaling_truncf %a, %b : f32, f64 to f32
  return
}
// -----
func.func @d(%a: vector<4xi1>, %b: vector<3xi32>) {
  %0 = arith.select %a, %b, %b : vector<4xi1>, vector<3xi32>
  return
}
// -----
func.func @e(%a: i1, %b: vector<3xi32>) {
  %0 = arith.select %a, %b, %b {x} : vector<3xi32>
  %1 = "arith.select"(%a, %b, %b) {x} : (i1, vector<3xi32>, vector<3xi32>) -> vector<3xi32>
  return
}
// -----
func.func @f() {
  %0 = arith.constant 4 : si32
  return
}
// -----
func.func @g() {
  %0 = arith.constant dense<[1, 2]> : vector<[2]xi32>
  return
}
// -----
func.func @h() {
  %0 = arith.constant "a" : i32
  return
}
// -----
func.func @i() {
  %0 = arith.constant 4 : i32
  %1 = arith.constant true
  %2 = arith.constant false
  %3 = arith.constant -7 : index
  %4 = arith.constant 1.5 : f32
  %5 = arith.constant 1.5
  %6 = arith.constant 12
  %7 = arith.constant dense<4> : tensor<4xi32>
  %8 = arith.constant 12 : i64
  %9 = arith.constant 0 : i1
  return
}
// -----
func.func @a(%a: tensor<4xi1>, %b: memref<4xi32>) {
  %0 = arith.select %a, %b, %b : tensor<4xi1>, memref<4xi32>
  return
}
// -----
func.func @b(%a: tensor<3xi1>, %b: i32) {
  %0 = arith.select %a, %b, %b : tensor<3xi1>, i32
  return
}
// -----
func.func @b(%a: tensor<3xi1>, %b: vector<3xi32>) {
  %0 = arith.select %a, %b, %b : tensor<3xi1>, vector<3xi32>
  return
}
// -----
func.func @b(%a: vector<[4]xi1>, %b: vector<4xi32>) {
  %0 = arith.select %a, %b, %b : vector<[4]xi1>, vector<4xi32>
  return
}
// -----
func.func @b(%a: i1, %b: vector<4xi32>) {
  %0 = arith.select %a, %b : vector<4xi32>
  return
}
// -----
func.func @b(%a: i1, %b: vector<4xi32>) {
  %0 = arith.select (%a, %b, %b) : vector<4xi32>
  return
}
// -----
func.func @b(%a: i1, %b: vector<4xi32>) {
  %0 = arith.select : vector<4xi32>
  return
}
// -----
func.func @b(%a: i1, %b: vector<4xi32>) {
  %0 = arith.select %a, %b, %b, %b : vector<4xi32>
  return
}
// -----
func.func @b(%a: i1, %b: vector<4xi32>) {
  %0 = arith.select %a, %b, %a : vector<4xi32>
  return
}
// -----
func.func @b(%a: i1, %b: vector<4xi32>) {
  %0 = arith.select %a, %b, %b {a = 1} vector<4xi32>
  return
}
// -----
func.func @flags(%a: i32, %x: f32, %y: vector<4xf32>, %i: index) {
  %0, %1 = arith.addui_extended %a, %a : i32, i1
  %2:2 = arith.mulsi_extended %a, %a : i32
  %3 = arith.addi %a, %a overflow<nsw, nuw> {x = 1} : i32
  %4 = arith.addi %a, %a overflow<none> : i32
  %5 = arith.addf %x, %x to_nearest_even fastmath<nnan, ninf> : f32
  %6 = arith.divf %y, %y fastmath<fast> : vector<4xf32>
  %7 = arith.cmpf ueq, %y, %y : vector<4xf32>
  %8 = arith.cmpi ult, %i, %i : index
  %9 = arith.divui %a, %a exact : i32
  %10 = arith.extui %a nneg : i32 to i64
  %11 = arith.truncf %x upward fastmath<contract> : f32 to f16
  %12 = arith.index_cast %i : index to i7
  %13 = arith.bitcast %x : f32 to i32
  return
}
// -----
func.func @unknown_flag(%a: i32) {
  %0 = arith.addi %a, %a overflow<nsw, nope> : i32
  return
}
// -----
func.func @unknown_predicate(%a: i32) {
  %0 = arith.cmpi less, %a, %a : i32
  return
}
// -----
func.func @index_to_index(%a: index) {
  %0 = arith.index_cast %a : index to index
  return
}
// -----
func.func @encodings(%a: tensor<4xi32, "a">) {
  %0 = arith.sitofp %a : tensor<4xi32, "a"> to tensor<4xf32, "b">
  return
}
