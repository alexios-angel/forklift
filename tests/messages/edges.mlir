// Texts that are easy to get wrong, some with a mistake.
#a = affine_map<(d0, d1) -> (d0 - d0 floordiv 4 * 4, (d0 * 4 + d1) floordiv 4, (d0 * 4 + d1 * 8) floordiv 4, d0 + d0 floordiv 4 * -4, d1 - d0 floordiv 4 * 4)>
"a.b"() {a = #a} : () -> ()
// -----
"a.b"() {a = dense<[1, 0]> : tensor<2xi1>} : () -> ()
// -----
"a.b"() {a = dense<[true, 2]> : tensor<2xi8>} : () -> ()
// -----
"a.b"() {a = "x // y"} : () -> () // z / w
"a.b"() {b = 1 / 2} : () -> ()
// -----
"a.b"() : () -> i16777216
// -----
"a.b"() {a = dense<[1, 2, 3]> : tensor<3xi8>, b = dense<[1, 2, 3, 4]> : tensor<4xi8>} : () -> ()
// -----
"a.b"() {a = "\\1z"} : () -> ()
// -----
"a.b"() {a = 0x7F : f8E4M3FN, b = 0x7E : f8E4M3FN, c = 0x7FC00000 : f32, d = 0x80 : f8E4M3FNUZ, e = 0x7C01 : f16} : () -> ()
// -----
"a.b"() {a = opaque<"x_y$z", "0x1"> : tensor<1xi8>} : () -> !x_y$z<"q">
// -----
"a.b"() {a = #x<"y"> : i32} : () -> ()
// -----
"a.b"() ({
^a(%t: token):
  "a.c"() : () -> ()
}) : () -> ()
// -----
"a.b"() {a = dense<1.0> : tensor<2xi8>} : () -> ()
// -----
%0 = "a.b"() : () -> i32
%1:2 = "a.c"(%0, %0) : (i32, i32) -> (i32, i32)
"a.d"(%0, %1#1) : (i32, i32) -> ()
// -----
"a.b"() : () -> ()
%0 = "a.c"() : () -> i16777215
// -----
%0 = "a.c"() : () -> i16777216
// -----
"a.b"() {a = affine_map<(d0) -> (* 2)>} : () -> ()
// -----
"a.b"() {a = affine_map<(d0) -> (d0 + * 2)>} : () -> ()
// -----
"a.b"() {a = sparse<[[0, 1]], [1]> : tensor<4xi32>} : () -> ()
// -----
"a.b"() {a = sparse<[[0, 1], [1, 1]], [1]> : tensor<4x4xi32>} : () -> ()
// -----
"a.b"() {a = affine_map<(d0, d1) -> (d0 * d1)>} : () -> ()
// -----
"a.b"() {a = [@b:
// -----
"a.b"() {a = distinct[8]<attribute
// -----
"a.b"() {a = [@b:: 1]} : () -> ()
