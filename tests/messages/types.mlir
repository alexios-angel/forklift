// One mistake in each part. Most messages show a type.
"a.b"() {x = dense<[1, 2]> : tensor<3xi32>} : () -> ()
// -----
"a.b"() {x = dense<> : tensor<3xi32>} : () -> ()
// -----
"a.b"() {x = dense<"0x0102"> : tensor<3xi32>} : () -> ()
// -----
"a.b"() {x = array<index: 1>} : () -> ()
// -----
"a.b"() {x = array<i3: 1>} : () -> ()
// -----
"a.b"() : () -> vector<4x!foo<"x">>
// -----
"a.b"() : () -> vector<0xi32>
// -----
"a.b"() {x = sparse<[[0, 5]], 1> : tensor<2x2xi32>} : () -> ()
// -----
"a.b"() {x = dense<[(1, 2), (3, 4)]> : tensor<3xcomplex<i32>>} : () -> ()
// -----
%0 = "a.b"() : () -> i32
"a.c"(%0) : (i64) -> ()
// -----
"a.c"(%0) : (i64) -> ()
%0 = "a.b"() : () -> i32
// -----
"a.b"() {x = #foo.bar : i32} : () -> ()
// -----
"a.b"() {x = 1.5 : i32} : () -> ()
// -----
"a.b"() {x = 300 : i8} : () -> ()
// -----
"a.b"() {x = dense<[1.5]> : tensor<1xi32>} : () -> ()
// -----
"a.b"() {x = dense<[[1], [2, 3]]> : tensor<2x2xi32>} : () -> ()
// -----
"a.b"() : () -> memref<4xtoken>
// -----
"a.b"() : () -> complex<index>
// -----
"a.b"() : () -> tensor<4xnone>
// -----
"a.b"() {x = -1 : ui8} : () -> ()
// -----
"a.b"() {x = @foo::bar} : () -> i128<
