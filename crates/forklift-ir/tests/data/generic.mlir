#loc4 = loc("arg")
#loc5 = loc("g.mlir":4:26)
#map = affine_map<(d0) -> (d0 floordiv 2 + 1)>
#set = affine_set<(d0)[s0] : (d0 - s0 >= 0, d0 == 0)>
"builtin.module"() ({
  "a.top"() ({
  ^bb0(%arg0: i32 loc("arg"), %arg1: tuple<i32, tensor<4x?xf32>> loc("g.mlir":4:26)):
    %0:2 = "a.two"(%arg0, %arg0)[^bb2, ^bb1] <{p = 1 : i64}> {b = [1, 2.500000e+00, "s\0A", unit], c = dense<[1, 2]> : tensor<2xi8>, d = array<i32: 1, -2>, e = @f::@g} : (i32, i32) -> (i32, index) loc(#loc6)
  ^bb1:  // pred: ^bb0
    "a.end"() {m = #map, s = #set} : () -> () loc(#loc7)
  ^bb2:  // pred: ^bb0
    "a.use"(%0#1, %0#0) ({
      "a.in"(%arg1) : (tuple<i32, tensor<4x?xf32>>) -> () loc(#loc9)
    }, {
    }) : (index, i32) -> () loc(#loc8)
    "a.end"() {t = 0x7FC00000 : f32, u = true, v = !unk.x<"a"[1]>, w = #unk.z} : () -> () loc(#loc10)
  }) : () -> () loc(#loc13)
  "builtin.module"() <{sym_name = "inner"}> ({
  ^bb0:
  }) {a.b = 3 : ui8} : () -> () loc(#loc11)
}) : () -> () loc(#loc)
#loc = loc("g.mlir":0:0)
#loc1 = loc("x")
#loc2 = loc("a":1:2)
#loc3 = loc(unknown)
#loc6 = loc("g.mlir":5:10)
#loc7 = loc("g.mlir":7:3)
#loc8 = loc("g.mlir":9:3)
#loc9 = loc("g.mlir":9:26)
#loc10 = loc("g.mlir":10:3)
#loc11 = loc("g.mlir":12:1)
#loc12 = loc(callsite(#loc2 at #loc3))
#loc13 = loc(fused<"m">[#loc1, #loc12])
