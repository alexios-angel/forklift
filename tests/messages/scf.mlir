// All of the dialect's own syntaxes, with what can be left out.
func.func @plain(%n: index, %c: i1, %t: tensor<4xf32>, %x: f32) -> f32 {
  scf.execute_region {
    cf.br ^bb1
  ^bb1:
    scf.yield
  } {note}
  %0 = scf.execute_region -> f32 no_inline {
    scf.yield %x : f32
  }
  %1:2 = scf.execute_region -> (f32, i1) {
    scf.yield %x, %c : f32, i1
  } {b, a = 1 : i8}
  scf.for %i = %n to %n step %n {
  }
  scf.for %i = %n to %n step %n {
    "test.use"(%i) : (index) -> ()
  } {note}
  %2 = scf.for %i = %n to %n step %n iter_args(%a = %x) -> (f32) {
    scf.yield %a : f32
  }
  %3:2 = scf.for %i = %n to %n step %n iter_args(%a = %x, %b = %c) -> (f32, i1) {
    scf.yield %a, %b : f32, i1
  } {note}
  scf.for unsigned %i = %n to %n step %n {
  }
  %4 = scf.if %c -> f32 {
    scf.yield %x : f32
  } else {
    scf.yield %x : f32
  }
  %5:2 = scf.if %c -> (f32, i1) {
    scf.yield %x, %c : f32, i1
  } else {
    scf.yield %x, %c : f32, i1
  } {note}
  scf.if %c {
  }
  scf.if %c {
  } else {
  }
  scf.if %c {
    scf.if %c {
      "test.use"() : () -> ()
    }
  } else {
    "test.use"() : () -> ()
    scf.yield {also}
  } {note}
  return %2 : f32
}
// -----
func.func @types(%a: i32, %b: vector<4xf32>) {
  scf.for %i = %a to %a step %a : i32 {
  }
  %0 = scf.for unsigned %i = %a to %a step %a iter_args(%c = %b) -> (vector<4xf32>) : i32 {
    scf.yield %c : vector<4xf32>
  } {note}
  scf.for %i = %a to %a step %a : i32 {
    "test.use"(%i) : (i32) -> ()
  } {note}
  return
}
// -----
func.func @forall(%n: index, %t: tensor<4xf32>) {
  %c0 = arith.constant 0 : index
  %c1 = arith.constant 1 : index
  %c2 = arith.constant 2 : index
  scf.forall (%i) in (4) {
  }
  scf.forall (%i, %j) in (4, %n) {
    "test.use"(%i, %j) : (index, index) -> ()
  } {note}
  scf.forall (%i, %j) = (0, 0) to (4, %n) step (1, 1) {
  }
  scf.forall (%i, %j) = (%c0, 0) to (4, %n) step (1, %c1) {
  }
  scf.forall (%i, %j) = (%c0, %c1) to (4, %n) step (%c2, %c1) {
  }
  scf.forall (%i) = (-1) to (4) step (2) {
  }
  %0 = scf.forall (%i) in (4) shared_outs(%o = %t) -> (tensor<4xf32>) {
    scf.forall.in_parallel {
    }
  }
  %1:2 = scf.forall (%i) = (1) to (4) step (2) shared_outs(%o = %t, %p = %t) -> (tensor<4xf32>, tensor<4xf32>) {
    scf.forall.in_parallel {
    } {also}
  } {note}
  scf.forall () in () {
  }
  return
}
// -----
func.func @parallel(%n: index, %x: f32) {
  scf.parallel (%i) = (%n) to (%n) step (%n) {
  }
  scf.parallel (%i, %j) = (%n, %n) to (%n, %n) step (%n, %n) {
    "test.use"(%i, %j) : (index, index) -> ()
    scf.reduce
  } {note}
  %0 = scf.parallel (%i) = (%n) to (%n) step (%n) init (%x) -> f32 {
    scf.reduce(%x : f32) {
    ^bb0(%a: f32, %b: f32):
      %1 = arith.addf %a, %b : f32
      scf.reduce.return %1 : f32
    }
  }
  %2:2 = scf.parallel (%i) = (%n) to (%n) step (%n) init (%x, %n) -> (f32, index) {
    scf.reduce(%x, %i : f32, index) {
    ^bb0(%a: f32, %b: f32):
      scf.reduce.return %a : f32
    }, {
    ^bb0(%a: index, %b: index):
      scf.reduce.return %a : index
    }
  } {note}
  return
}
// -----
func.func @while(%c: i1, %x: f32, %n: index) {
  scf.while : () -> () {
    scf.condition(%c)
  } do {
  ^bb0:
    scf.yield
  }
  %0 = scf.while (%a = %x) : (f32) -> f32 {
    scf.condition(%c) %a : f32
  } do {
  ^bb0(%b: f32):
    scf.yield %b : f32
  }
  %1:2 = scf.while (%a = %x, %b = %n) : (f32, index) -> (index, i1) {
    scf.condition(%c) %b, %c : index, i1
  } do {
  ^bb0(%d: index, %e: i1):
    scf.yield %x, %d : f32, index
  } attributes {note}
  scf.while () : () -> () {
    scf.condition(%c) {also}
  } do {
    scf.yield
  }
  return
}
// -----
func.func @switch(%n: index, %x: f32) {
  scf.index_switch %n
  default {
  }
  scf.index_switch %n attributes {note}
  case 2 {
    scf.yield
  }
  case -5 {
    "test.use"() : () -> ()
    scf.yield
  }
  default {
    scf.yield
  }
  %0:2 = scf.index_switch %n -> f32, index
  case 2 {
    scf.yield %x, %n : f32, index
  }
  default {
    scf.yield %x, %n : f32, index
  }
  return
}
// -----
func.func @f(%n: index) {
  %0 = scf.for %i = %n to %n step %n iter_args(%a = %n) {
    scf.yield %a : index
  }
  return
}
// -----
func.func @f(%n: index) {
  %0 = scf.for %i = %n to %n step %n iter_args(%a = %n) -> (index, index) {
    scf.yield %a : index
  }
  return
}
// -----
func.func @f(%n: index) {
  %0 = scf.for %i = %n to %n step %n iter_args -> (index) {
    scf.yield %n : index
  }
  return
}
// -----
func.func @f(%n: index) {
  %0 = scf.for %i = %n to %n step %n iter_args(%a : index = %n) -> (index) {
    scf.yield %n : index
  }
  return
}
// -----
func.func @f(%n: index, %x: f32) {
  %0 = scf.for %i = %n to %n step %n iter_args(%a = %x) -> (index) {
    scf.yield %n : index
  }
  return
}
// -----
func.func @f(%n: index) {
  scf.for %i = %n to %n step %n : i32 {
  }
  return
}
// -----
func.func @f(%n: index) {
  scf.for %i = %n to %n {
  }
  return
}
// -----
func.func @f(%n: index) {
  scf.for %i : index = %n to %n step %n {
  }
  return
}
// -----
func.func @f(%n: index) {
  scf.for %i = %i to %n step %n {
  }
  return
}
// -----
func.func @f(%n: index) {
  scf.for %i = %n to %n step %inner {
    %inner = arith.constant 1 : index
  }
  return
}
// -----
func.func @f(%n: f32) {
  scf.for %i = %n to %n step %n : f32 {
  }
  return
}
// -----
func.func @f(%n: index) {
  scf.for %i = %n to %n step %n {
  ^bb0:
    scf.yield
  ^bb1:
    scf.yield
  }
  return
}
// -----
func.func @f(%n: index) {
  scf.for %i = %n to %n step %n {
    scf.yield %n : index
  }
  return
}
// -----
func.func @f(%n: index) {
  %0 = scf.for %i = %n to %n step %n iter_args(%a = %n) -> (index) {
  }
  return
}
// -----
func.func @f(%n: index) {
  %0 = scf.for %i = %n to %n step %n iter_args(%a = %n) -> (index) {
    func.return
  }
  return
}
// -----
func.func @f(%n: index) {
  "scf.for"(%n, %n, %n) ({
    "scf.yield"() : () -> ()
  }) : (index, index, index) -> ()
  return
}
// -----
func.func @f(%n: index) {
  "scf.for"(%n, %n, %n) ({
  ^bb0(%i: i32):
    "scf.yield"() : () -> ()
  }) : (index, index, index) -> ()
  return
}
// -----
func.func @f(%n: index) {
  "scf.for"(%n, %n, %n, %n) ({
  ^bb0(%i: index):
    "scf.yield"(%n) : (index) -> ()
  }) : (index, index, index, index) -> index
  return
}
// -----
func.func @f(%n: index) {
  "scf.for"(%n, %n, %n, %n) ({
  ^bb0(%i: index, %a: index):
    "scf.yield"(%n) : (index) -> ()
  }) : (index, index, index, index) -> ()
  return
}
// -----
func.func @f(%n: index) {
  %0 = "scf.for"(%n, %n, %n, %n) ({
  ^bb0(%i: index, %a: index, %b: index):
    "scf.yield"(%n) : (index) -> ()
  }) : (index, index, index, index) -> index
  return
}
// -----
func.func @f(%n: index) {
  %0 = "scf.for"(%n, %n, %n, %n) ({
  ^bb0(%i: index, %a: index):
    "scf.yield"(%n, %n) : (index, index) -> ()
  }) : (index, index, index, index) -> index
  return
}
// -----
func.func @f(%n: index, %x: f32) {
  %0 = "scf.for"(%n, %n, %n, %x) ({
  ^bb0(%i: index, %a: index):
    "scf.yield"(%n) : (index) -> ()
  }) : (index, index, index, f32) -> index
  return
}
// -----
func.func @f(%n: index, %x: f32) {
  %0 = "scf.for"(%n, %n, %n, %n) ({
  ^bb0(%i: index, %a: index):
    "scf.yield"(%x) : (f32) -> ()
  }) : (index, index, index, index) -> index
  return
}
// -----
func.func @f(%n: index, %x: f32) {
  %0 = "scf.for"(%n, %n, %n, %n) ({
  ^bb0(%i: index, %a: index):
    "scf.yield"(%n) : (index) -> ()
  }) : (index, index, index, index) -> f32
  return
}
// -----
func.func @f(%c: i1) {
  scf.if %c -> i32 {
    %0 = arith.constant 1 : i32
    scf.yield %0 : i32
  }
  return
}
// -----
func.func @f(%c: i1) {
  scf.if %c -> {
  }
  return
}
// -----
func.func @f(%c: i32) {
  scf.if %c {
  }
  return
}
// -----
func.func @f(%c: i1) {
  scf.if %c {
    scf.yield %c : i1
  }
  return
}
// -----
func.func @f(%c: i1) {
  %0 = scf.if %c -> i32 {
  } else {
  }
  return
}
// -----
func.func @f(%c: i1) {
  %0 = scf.if %c -> i32 {
    scf.yield %c : i1
  } else {
    scf.yield %c : i1
  }
  return
}
// -----
func.func @f(%c: i1) {
  "scf.if"(%c) ({
  ^bb0(%a: i32):
    "scf.yield"() : () -> ()
  }, {
  }) : (i1) -> ()
  return
}
// -----
func.func @f(%c: i1) {
  "scf.if"(%c) ({
    "scf.yield"() : () -> ()
  }) : (i1) -> ()
  return
}
// -----
func.func @f(%c: i1) {
  "scf.if"(%c) ({
  }, {
  }) : (i1) -> ()
  return
}
// -----
func.func @f(%c: i1) {
  "scf.if"(%c) ({
    "test.use"() : () -> ()
  }, {
  }) : (i1) -> ()
  return
}
// -----
func.func @f() {
  scf.execute_region {
  }
  return
}
// -----
func.func @f() {
  scf.execute_region {
  ^bb0(%a: i32):
    scf.yield
  }
  return
}
// -----
func.func @f() {
  scf.execute_region -> i32 {
    scf.yield
  }
  return
}
// -----
func.func @f() {
  scf.execute_region {
    func.return
  }
  return
}
// -----
func.func @f() {
  scf.execute_region {
    "test.use"() : () -> ()
  }
  return
}
// -----
func.func @f(%n: index) {
  scf.forall (%i, %j) in (4) {
  }
  return
}
// -----
func.func @f(%n: index) {
  scf.forall (%i) in (4, %n) {
  }
  return
}
// -----
func.func @f(%n: index) {
  scf.forall (%i) = (0) to (4) {
  }
  return
}
// -----
func.func @f(%n: index) {
  scf.forall (%i) = (0, 1) to (4) step (1) {
  }
  return
}
// -----
func.func @f(%n: i32) {
  scf.forall (%i) in (%n) {
  }
  return
}
// -----
func.func @f(%n: index) {
  scf.forall (%i) in (x) {
  }
  return
}
// -----
func.func @f(%n: index) {
  scf.forall (%i) in 4 {
  }
  return
}
// -----
func.func @f(%n: index) {
  scf.forall %i in (4) {
  }
  return
}
// -----
func.func @f(%n: index) {
  scf.forall (%i : index) in (4) {
  }
  return
}
// -----
func.func @f(%n: index) {
  scf.forall (4) in (4) {
  }
  return
}
// -----
func.func @f(%n: index) {
  scf.forall (%i) in (4 {
  }
  return
}
// -----
func.func @f(%t: tensor<4xf32>) {
  scf.forall (%i) in (4) shared_outs(%o = %t) {
  }
  return
}
// -----
func.func @f(%t: tensor<4xf32>) {
  %0 = scf.forall (%i) in (4) shared_outs(%o = %t) -> (tensor<5xf32>) {
  }
  return
}
// -----
func.func @f(%t: tensor<4xf32>) {
  %0:2 = scf.forall (%i) in (4) shared_outs(%o = %t) -> (tensor<4xf32>, tensor<4xf32>) {
  }
  return
}
// -----
func.func @f(%t: f32) {
  %0 = scf.forall (%i) in (4) shared_outs(%o = %t) -> (f32) {
  }
  return
}
// -----
func.func @f(%t: tensor<4xf32>) {
  %0 = scf.forall (%i) in (4) -> (tensor<4xf32>) {
  }
  return
}
// -----
func.func @f() {
  scf.forall (%i) in (4) {
    scf.yield
  }
  return
}
// -----
func.func @f() {
  scf.forall (%i) in (4) {
    scf.forall.in_parallel {
      %0 = arith.constant 1 : i32
    }
  }
  return
}
// -----
func.func @f() {
  scf.forall (%i) in (4) {
    scf.forall.in_parallel {
      scf.yield
    }
  }
  return
}
// -----
func.func @f() {
  scf.forall.in_parallel {
  }
  return
}
// -----
func.func @f(%n: index) {
  "scf.forall"(%n) <{operandSegmentSizes = array<i32: 0, 0, 0, 1>, staticLowerBound = array<i64: 0>, staticStep = array<i64: 1>, staticUpperBound = array<i64: 4>}> ({
  ^bb0(%i: index, %j: index):
    "scf.forall.in_parallel"() ({
    ^bb0:
    }) : () -> ()
  }) : (index) -> ()
  return
}
// -----
func.func @f(%n: index) {
  "scf.forall"() <{operandSegmentSizes = array<i32: 0, 0, 0, 0>, staticLowerBound = array<i64: 0>, staticStep = array<i64: 1>, staticUpperBound = array<i64: 4>}> ({
  ^bb0(%i: index, %j: index):
    "scf.forall.in_parallel"() ({
    ^bb0:
    }) : () -> ()
  }) : () -> ()
  return
}
// -----
func.func @f(%n: index) {
  "scf.forall"() <{operandSegmentSizes = array<i32: 0, 0, 0, 0>, staticLowerBound = array<i64: 0>, staticStep = array<i64: 1>, staticUpperBound = array<i64: 4>}> ({
  ^bb0(%i: i32):
    "scf.forall.in_parallel"() ({
    ^bb0:
    }) : () -> ()
  }) : () -> ()
  return
}
// -----
func.func @f(%n: index) {
  "scf.forall"() <{operandSegmentSizes = array<i32: 0, 0, 0, 0>, staticLowerBound = array<i64: 0, 0>, staticStep = array<i64: 1>, staticUpperBound = array<i64: 4>}> ({
  ^bb0(%i: index):
    "scf.forall.in_parallel"() ({
    ^bb0:
    }) : () -> ()
  }) : () -> ()
  return
}
// -----
func.func @f(%n: index) {
  "scf.forall"(%n) <{operandSegmentSizes = array<i32: 1, 0, 0, 0>, staticLowerBound = array<i64: 0>, staticStep = array<i64: 1>, staticUpperBound = array<i64: 4>}> ({
  ^bb0(%i: index):
    "scf.forall.in_parallel"() ({
    ^bb0:
    }) : () -> ()
  }) : (index) -> ()
  return
}
// -----
func.func @f(%n: index) {
  "scf.forall"() <{operandSegmentSizes = array<i32: 0, 0, 0, 0>, staticLowerBound = array<i64: 0>, staticStep = array<i64: -9223372036854775808>, staticUpperBound = array<i64: 4>}> ({
  ^bb0(%i: index):
    "scf.forall.in_parallel"() ({
    ^bb0:
    }) : () -> ()
  }) : () -> ()
  return
}
// -----
func.func @f(%t: tensor<4xf32>) {
  %0 = "scf.forall"(%t) <{operandSegmentSizes = array<i32: 0, 0, 0, 1>, staticLowerBound = array<i64: 0>, staticStep = array<i64: 1>, staticUpperBound = array<i64: 4>}> ({
  ^bb0(%i: index, %o: tensor<5xf32>):
    "scf.forall.in_parallel"() ({
    ^bb0:
    }) : () -> ()
  }) : (tensor<4xf32>) -> tensor<4xf32>
  return
}
// -----
func.func @f(%t: tensor<4xf32>) {
  %0 = "scf.forall"(%t) <{operandSegmentSizes = array<i32: 0, 0, 0, 1>, staticLowerBound = array<i64: 0>, staticStep = array<i64: 1>, staticUpperBound = array<i64: 4>}> ({
  ^bb0(%i: index, %o: tensor<4xf32>):
    "scf.forall.in_parallel"() ({
    ^bb0:
    }) : () -> ()
  }) : (tensor<4xf32>) -> tensor<5xf32>
  return
}
// -----
func.func @f(%n: index) {
  scf.parallel (%i, %j) = (%n) to (%n) step (%n) {
  }
  return
}
// -----
func.func @f(%n: index) {
  scf.parallel (%i) = (%n) to (%n, %n) step (%n) {
  }
  return
}
// -----
func.func @f(%n: index) {
  scf.parallel () = () to () step () {
  }
  return
}
// -----
func.func @f(%n: index) {
  scf.parallel %i = (%n) to (%n) step (%n) {
  }
  return
}
// -----
func.func @f(%n: index) {
  scf.parallel (%i) = %n to (%n) step (%n) {
  }
  return
}
// -----
func.func @f(%n: index) {
  %c0 = arith.constant 0 : index
  scf.parallel (%i) = (%n) to (%n) step (%c0) {
  }
  return
}
// -----
func.func @f(%n: index) {
  %c-1 = arith.constant -1 : index
  scf.parallel (%i) = (%n) to (%n) step (%c-1) {
  }
  return
}
// -----
func.func @f(%n: index) {
  scf.parallel (%i) = (%n) to (%n) step (%n) init (%n) {
  }
  return
}
// -----
func.func @f(%n: index) {
  %0 = scf.parallel (%i) = (%n) to (%n) step (%n) -> index {
  }
  return
}
// -----
func.func @f(%n: index) {
  %0 = scf.parallel (%i) = (%n) to (%n) step (%n) init (%n) -> index {
  }
  return
}
// -----
func.func @f(%n: index) {
  %0 = scf.parallel (%i) = (%n) to (%n) step (%n) init (%n) -> f32 {
  }
  return
}
// -----
func.func @f(%n: index, %x: f32) {
  %0 = scf.parallel (%i) = (%n) to (%n) step (%n) init (%x) -> f32 {
    scf.reduce(%n : index) {
    ^bb0(%a: index, %b: index):
      scf.reduce.return %a : index
    }
  }
  return
}
// -----
func.func @f(%n: index, %x: f32) {
  scf.parallel (%i) = (%n) to (%n) step (%n) {
    scf.reduce(%x : f32) {
    ^bb0(%a: f32, %b: f32):
      scf.reduce.return %a : f32
    }
  }
  return
}
// -----
func.func @f(%n: index, %x: f32) {
  %0 = scf.parallel (%i) = (%n) to (%n) step (%n) init (%x) -> f32 {
    scf.reduce(%x : f32) {
    ^bb0(%a: f32):
      scf.reduce.return %a : f32
    }
  }
  return
}
// -----
func.func @f(%n: index, %x: f32) {
  %0 = scf.parallel (%i) = (%n) to (%n) step (%n) init (%x) -> f32 {
    scf.reduce(%x : f32) {
    ^bb0(%a: f32, %b: f32):
      scf.yield %a : f32
    }
  }
  return
}
// -----
func.func @f(%n: index, %x: f32) {
  %0 = scf.parallel (%i) = (%n) to (%n) step (%n) init (%x) -> f32 {
    scf.reduce(%x : f32) {
    ^bb0(%a: f32, %b: f32):
      scf.reduce.return %n : index
    }
  }
  return
}
// -----
func.func @f(%n: index, %x: f32) {
  %0 = scf.parallel (%i) = (%n) to (%n) step (%n) init (%x) -> f32 {
    scf.reduce(%x : f32) {
    }
  }
  return
}
// -----
func.func @f(%n: index, %x: f32) {
  %0 = scf.parallel (%i) = (%n) to (%n) step (%n) init (%x) -> f32 {
    "scf.reduce"(%x) : (f32) -> ()
  }
  return
}
// -----
func.func @f(%n: index, %x: f32) {
  scf.parallel (%i) = (%n) to (%n) step (%n) {
    scf.yield
  }
  return
}
// -----
func.func @f(%n: index) {
  "scf.parallel"(%n, %n, %n) <{operandSegmentSizes = array<i32: 1, 1, 1, 0>}> ({
  ^bb0(%i: index, %j: index):
    "scf.reduce"() : () -> ()
  }) : (index, index, index) -> ()
  return
}
// -----
func.func @f(%n: index) {
  "scf.parallel"(%n, %n, %n) <{operandSegmentSizes = array<i32: 1, 1, 1, 0>}> ({
  ^bb0(%i: i32):
    "scf.reduce"() : () -> ()
  }) : (index, index, index) -> ()
  return
}
// -----
func.func @f() {
  scf.reduce
}
// -----
func.func @f(%x: f32) {
  scf.reduce.return %x : f32
}
// -----
func.func @f(%c: i1) {
  scf.while : i32 {
    scf.condition(%c)
  } do {
    scf.yield
  }
  return
}
// -----
func.func @f(%c: i1) {
  scf.while : (i1) -> () {
    scf.condition(%c)
  } do {
    scf.yield
  }
  return
}
// -----
func.func @f(%c: i1) {
  scf.while (%a = %c) : (i32) -> () {
    scf.condition(%c)
  } do {
    scf.yield
  }
  return
}
// -----
func.func @f(%c: i1) {
  scf.while (%a = %c) : (i1, i1) -> () {
    scf.condition(%c)
  } do {
    scf.yield
  }
  return
}
// -----
func.func @f(%c: i1) {
  scf.while : () -> () {
    scf.condition(%c)
  } {
    scf.yield
  }
  return
}
// -----
func.func @f(%c: i1) {
  scf.while : () -> () {
    scf.condition(%c)
  } do {
    scf.yield
  } {note}
  return
}
// -----
func.func @f(%c: i1) {
  scf.while : () -> () {
    scf.yield
  } do {
    scf.yield
  }
  return
}
// -----
func.func @f(%c: i1) {
  scf.while : () -> () {
    scf.condition(%c)
  } do {
    scf.condition(%c)
  }
  return
}
// -----
func.func @f(%c: i1) {
  scf.while : () -> () {
    scf.condition(%c)
  } do {
  }
  return
}
// -----
func.func @f(%c: i1) {
  scf.while : () -> () {
    scf.condition(%c) %c : i1
  } do {
    scf.yield
  }
  return
}
// -----
func.func @f(%c: i1, %x: f32) {
  %0 = scf.while : () -> i1 {
    scf.condition(%c) %x : f32
  } do {
  ^bb0(%a: i1):
    scf.yield
  }
  return
}
// -----
func.func @f(%c: i1, %x: f32) {
  %0 = scf.while : () -> i1 {
    scf.condition(%c) %c : i1
  } do {
  ^bb0(%a: f32):
    scf.yield
  }
  return
}
// -----
func.func @f(%c: i1, %x: f32) {
  %0 = scf.while (%a = %x) : (f32) -> i1 {
    scf.condition(%c) %c : i1
  } do {
  ^bb0(%b: i1):
    scf.yield %b : i1
  }
  return
}
// -----
func.func @f(%c: i1, %x: f32) {
  %0 = scf.while (%a = %x) : (f32) -> i1 {
    scf.condition(%c) %c : i1
  } do {
  ^bb0(%b: i1):
    scf.yield
  }
  return
}
// -----
func.func @f(%c: i1) {
  scf.condition(%c)
}
// -----
func.func @f(%n: index) {
  scf.index_switch %n
  case 1 {
    scf.yield
  }
  case 1 {
    scf.yield
  }
  default {
  }
  return
}
// -----
func.func @f(%n: index) {
  %0 = scf.index_switch %n -> index
  case 1 {
    scf.yield
  }
  default {
    scf.yield %n : index
  }
  return
}
// -----
func.func @f(%n: index) {
  %0 = scf.index_switch %n -> index
  case 1 {
    scf.yield %n : index
  }
  default {
  }
  return
}
// -----
func.func @f(%n: index, %x: f32) {
  %0 = scf.index_switch %n -> index
  case 1 {
    scf.yield %x : f32
  }
  default {
    scf.yield %n : index
  }
  return
}
// -----
func.func @f(%n: index) {
  scf.index_switch %n
  case 1 {
    scf.yield
  }
  return
}
// -----
func.func @f(%n: index) {
  scf.index_switch %n
  case x {
    scf.yield
  }
  default {
  }
  return
}
// -----
func.func @f(%n: index) {
  "scf.index_switch"(%n) <{cases = array<i64: 1, 2>}> ({
    "scf.yield"() : () -> ()
  }, {
    "scf.yield"() : () -> ()
  }) : (index) -> ()
  return
}
// -----
func.func @f(%n: index) {
  "scf.index_switch"(%n) <{cases = array<i64: 1>}> ({
    "scf.yield"() : () -> ()
  }, {
    "cf.br"()[^bb1] : () -> ()
  ^bb1:
    "scf.yield"() : () -> ()
  }) : (index) -> ()
  return
}
// -----
func.func @f() {
  scf.yield
}
// -----
func.func @f(%n: index) {
  scf.for %i = %n to %n step %n {
    "test.use"() : () -> ()
    scf.yield
    "test.use"() : () -> ()
  }
  return
}
