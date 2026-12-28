"a.b"() {a = dense<tensor<3xi32> : [1 : i32, 2 : i32, 3 : i32]>} : () -> ()
// -----
"a.b"() {a = dense<vector<2x2xf32> : [[1.0 : f32, 2.5 : f32], [0.0 : f32, -1.0 : f32]]>} : () -> ()
// -----
"a.b"() {a = dense<tensor<2xcomplex<f32>> : [[1.0 : f32, 2.0 : f32], [3.0 : f32, 4.0 : f32]]>} : () -> ()
// -----
"a.b"() {a = dense<tensor<2xcomplex<f32>> : [[1.0 : f32], [3.0 : f32, 4.0 : f32]]>} : () -> ()
// -----
"a.b"() {a = dense<tensor<2xindex> : [1 : index, 2 : index]>, b = dense<tensor<4xi1> : [true, false, false, true]>, c = dense<tensor<4xi64> : 5>} : () -> ()
// -----
"a.b"() {a = dense<tensor<i32> : 5 : i32>} : () -> ()
// -----
"a.b"() {a = dense<tensor<i32> : [5 : i32]>} : () -> ()
// -----
"a.b"() {a = dense<tensor<0xi32> : []>} : () -> ()
// -----
"a.b"() {a = dense<tensor<2x0xi32> : [[], []]>} : () -> ()
// -----
"a.b"() {a = dense<tensor<3xi32> : [1 : i32, 2 : i32]>} : () -> ()
// -----
"a.b"() {a = dense<tensor<3xi32> : [1 : i32, 2 : i64]>} : () -> ()
// -----
"a.b"() {a = dense<tensor<3xi32> : [foo]>} : () -> ()
// -----
"a.b"() {a = dense<tensor<?xi32> : [1 : i32]>} : () -> ()
// -----
"a.b"() {a = dense<i32 : [1 : i32]>} : () -> ()
// -----
"a.b"() {a = dense<tensor<2x!a.b> : [1 : i32]>} : () -> ()
// -----
"a.b"() {a = dense<tensor<2xi32> [1 : i32]>} : () -> ()
// -----
"a.b"() {a = dense<tensor<2xi32> : [1 : i32, 2 : i32] : tensor<2xi32>} : () -> ()
// -----
"a.b"() {a = dense<tensor<2x2xi32> : [1 : i32, 2 : i32]>} : () -> ()
// -----
"a.b"() {a = dense<tensor<2x2xi32> : 1 : i32>, b = dense<(1.0, 2.0)> : tensor<2xcomplex<f32>>} : () -> ()
// -----
"a.b"() {a = dense<tensor<2x2xi32> : [[1 : i32, 2 : i32, 3 : i32], [1 : i32]]>} : () -> ()
// -----
"a.b"() {a = dense<memref<2xi32> : [1 : i32, 2 : i32]>} : () -> ()
// -----
"a.b"() {a = dense<tensor<*xi32> : [1 : i32, 2 : i32]>} : () -> ()
