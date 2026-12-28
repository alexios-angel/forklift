module {
  func.func @std_for(%arg0: index, %arg1: index, %arg2: index) {
    return
  }
}

// -----
module {
  func.func @std_for_i32(%arg0: i32, %arg1: i32, %arg2: i32) {
    return
  }
}

// -----
module {
  func.func @scf_for_i64_iter(%arg0: i64, %arg1: i64) {
    %c1_i64 = arith.constant 1 : i64
    %c0_i64 = arith.constant 0 : i64
    return
  }
}

// -----
module {
  func.func @std_if(%arg0: i1, %arg1: f32) {
    return
  }
}

// -----
module {
  func.func @std_if_else(%arg0: i1, %arg1: f32) {
    return
  }
}

// -----
module {
  func.func @std_parallel_loop(%arg0: index, %arg1: index, %arg2: index, %arg3: index, %arg4: index) {
    %c1 = arith.constant 1 : index
    return
  }
}

// -----
module {
  func.func @parallel_explicit_yield(%arg0: index, %arg1: index, %arg2: index) {
    return
  }
}

// -----
module {
  func.func @std_if_yield(%arg0: i1, %arg1: f32) {
    return
  }
}

// -----
module {
  func.func @std_for_yield(%arg0: index, %arg1: index, %arg2: index) {
    %cst = arith.constant 0.000000e+00 : f32
    return
  }
}

// -----
module {
  func.func @std_for_yield_multi(%arg0: index, %arg1: index, %arg2: index) {
    %cst = arith.constant 0.000000e+00 : f32
    %c1_i32 = arith.constant 1 : i32
    %cst_0 = arith.constant 1.000000e+00 : f32
    return
  }
}

// -----
module {
  func.func @while() {
    %0 = "test.get_some_value"() : () -> i32
    %1 = "test.get_some_value"() : () -> f32
    %2:2 = scf.while (%arg0 = %0, %arg1 = %1) : (i32, f32) -> (i64, f64) {
      %3:2 = "test.some_operation"(%arg0, %arg1) : (i32, f32) -> (i64, f64)
      %4 = "test.some_condition"(%arg0, %arg1) : (i32, f32) -> i1
      scf.condition(%4) %3#0, %3#1 : i64, f64
    } do {
    ^bb0(%arg0: i64, %arg1: f64):
      %3:2 = "test.some_operation"(%arg0, %arg1) : (i64, f64) -> (i32, f32)
      scf.yield %3#0, %3#1 : i32, f32
    } attributes {foo = "bar"}
    return
  }
}

// -----
module {
  func.func @infinite_while() {
    %true = arith.constant true
    return
  }
}

// -----
module {
  func.func @execute_region() -> i64 {
    %0 = scf.execute_region -> i64 {
      %c1_i64 = arith.constant 1 : i64
      scf.yield %c1_i64 : i64
    }
    return %0 : i64
  }
}

// -----
module {
  func.func @switch(%arg0: index) -> i32 {
    %0 = scf.index_switch %arg0 -> i32 
    case 2 {
      %c10_i32 = arith.constant 10 : i32
      scf.yield %c10_i32 : i32
    }
    case 5 {
      %c20_i32 = arith.constant 20 : i32
      scf.yield %c20_i32 : i32
    }
    default {
      %c30_i32 = arith.constant 30 : i32
      scf.yield %c30_i32 : i32
    }
    return %0 : i32
  }
}

