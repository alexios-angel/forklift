// Where a message points: places without a file, inlined code, tabs and letters of several bytes.
func.func @a(%x: i32) {
	"cf.br"(%x) : (i32) -> () loc(unknown)
}
// -----
func.func @a(%x: i32) {
	"cf.br"(%x) : (i32) -> () loc("named")
}
// -----
func.func @a(%x: i32) {
	"cf.br"(%x) : (i32) -> () loc(callsite("foo" at "bar.mlir":3:4))
}
// -----
func.func @a(%x: i32) {
	"cf.br"(%x) : (i32) -> () loc(callsite("places.mlir":3:1 at callsite("places.mlir":1:1 at "places.mlir":3:2)))
}
// -----
func.func @a(%x: i32) {
	"cf.br"(%x) : (i32) -> () loc(fused["x", callsite("places.mlir":2:3 at "y"("places.mlir":2:4))])
}
// -----
func.func @a(%x: i32) {
	"cf.br"(%x) : (i32) -> () loc("places.mlir":2:0)
}
// -----
func.func @a(%x: i32) {
	"cf.br"(%x) : (i32) -> () loc("places.mlir":4:2)
}
// -----
func.func @a(%x: i32) {
	"cf.br"(%x) : (i32) -> () loc("places.mlir":4:3)
}
// -----
func.func @a(%x: i32) {
	"cf.br"(%x) : (i32) -> () loc("places.mlir":4000:1)
}
// -----
func.func @a(%x: i32) {
	"cf.br"(%x) : (i32) -> () loc("places.mlir":3:1)
}
// -----
func.func @a(%x: i32) {
		cf.br	^bb1(%x : i64)
}
// -----
func.func @a(%x: i32) {
  	  cf.br  		^bb1(%x :	i64)
}
// -----
func.func @a(%x: i32) { // café
 cf.br ^bb1(%x : i64) //	é
}
// -----
func.func @a(%x: i32) {
  "x.y"() : () -> (
