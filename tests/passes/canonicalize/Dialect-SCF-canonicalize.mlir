module {
  func.func @single_iteration_reduce(%arg0: index, %arg1: index) -> (index, index) {
    %c1 = arith.constant 1 : index
    %c3 = arith.constant 3 : index
    %0 = arith.addi %arg0, %c1 : index
    %1 = arith.muli %arg1, %c3 : index
    return %0, %1 : index, index
  }
}

// -----
module {
  func.func private @side_effect()
  func.func @one_unused(%arg0: i1) -> index {
    %0 = scf.if %arg0 -> (index) {
      func.call @side_effect() : () -> ()
      %1 = "test.value0"() : () -> index
      %2 = "test.value1"() : () -> index
      scf.yield %2 : index
    } else {
      %1 = "test.value2"() : () -> index
      %2 = "test.value3"() : () -> index
      scf.yield %2 : index
    }
    return %0 : index
  }
}

// -----
module {
  func.func private @side_effect()
  func.func @nested_unused(%arg0: i1, %arg1: i1) -> index {
    %0 = scf.if %arg0 -> (index) {
      %1 = scf.if %arg1 -> (index) {
        func.call @side_effect() : () -> ()
        %2 = "test.value0"() : () -> index
        %3 = "test.value1"() : () -> index
        scf.yield %3 : index
      } else {
        %2 = "test.value2"() : () -> index
        %3 = "test.value3"() : () -> index
        scf.yield %3 : index
      }
      scf.yield %1 : index
    } else {
      %1 = "test.value0_2"() : () -> index
      %2 = "test.value1_2"() : () -> index
      scf.yield %2 : index
    }
    return %0 : index
  }
}

// -----
module {
  func.func private @side_effect()
  func.func @all_unused(%arg0: i1) {
    scf.if %arg0 {
      func.call @side_effect() : () -> ()
    } else {
      func.call @side_effect() : () -> ()
    }
    return
  }
}

// -----
module {
  func.func @empty_if1(%arg0: i1) {
    return
  }
}

// -----
module {
  func.func @empty_if2(%arg0: i1) {
    return
  }
}

// -----
module {
  func.func @to_select1(%arg0: i1) -> index {
    %c0 = arith.constant 0 : index
    %c1 = arith.constant 1 : index
    %0 = arith.select %arg0, %c0, %c1 : index
    return %0 : index
  }
}

// -----
module {
  func.func @to_select_same_val(%arg0: i1) -> (index, index) {
    %c0 = arith.constant 0 : index
    %c1 = arith.constant 1 : index
    %0 = arith.select %arg0, %c0, %c1 : index
    return %0, %c1 : index, index
  }
}

// -----
module {
  func.func @to_select_with_body(%arg0: i1) -> index {
    %c0 = arith.constant 0 : index
    %c1 = arith.constant 1 : index
    %0 = arith.select %arg0, %c0, %c1 : index
    scf.if %arg0 {
      "test.op"() : () -> ()
    }
    return %0 : index
  }
}

// -----
module {
  func.func @to_select2(%arg0: i1) -> (index, index) {
    %c0 = arith.constant 0 : index
    %c1 = arith.constant 1 : index
    %c2 = arith.constant 2 : index
    %c3 = arith.constant 3 : index
    %0 = arith.select %arg0, %c0, %c2 : index
    %1 = arith.select %arg0, %c1, %c3 : index
    return %0, %1 : index, index
  }
}

// -----
module {
  func.func private @make_i32() -> i32
  func.func @for_yields_2(%arg0: index, %arg1: index, %arg2: index) -> i32 {
    %0 = call @make_i32() : () -> i32
    return %0 : i32
  }
}

// -----
module {
  func.func private @make_i32() -> i32
  func.func @for_yields_3(%arg0: index, %arg1: index, %arg2: index) -> (i32, i32, i32) {
    %0 = call @make_i32() : () -> i32
    %1 = call @make_i32() : () -> i32
    %2 = scf.for %arg3 = %arg0 to %arg1 step %arg2 iter_args(%arg4 = %0) -> (i32) {
      %3 = func.call @make_i32() : () -> i32
      scf.yield %3 : i32
    } {some_attr}
    return %0, %2, %1 : i32, i32, i32
  }
}

// -----
module {
  func.func @for_yields_4() -> i32 {
    %c4_i32 = arith.constant 4 : i32
    return %c4_i32 : i32
  }
}

// -----
module {
  func.func @constant_iter_arg(%arg0: index, %arg1: index, %arg2: index) {
    %c0_i32 = arith.constant 0 : i32
    scf.for %arg3 = %arg0 to %arg1 step %arg2 {
      "test.use"(%c0_i32) : (i32) -> ()
    }
    return
  }
}

// -----
module {
  func.func @replace_true_if() {
    "test.op"() : () -> ()
    return
  }
}

// -----
module {
  func.func @remove_false_if() {
    return
  }
}

// -----
module {
  func.func @replace_true_if_with_values() {
    %0 = "test.op"() : () -> i32
    "test.consume"(%0) : (i32) -> ()
    return
  }
}

// -----
module {
  func.func @replace_false_if_with_values() {
    %0 = "test.other_op"() : () -> i32
    "test.consume"(%0) : (i32) -> ()
    return
  }
}

// -----
module {
  func.func @merge_nested_if(%arg0: i1, %arg1: i1) {
    %0 = arith.andi %arg0, %arg1 : i1
    scf.if %0 {
      "test.op"() : () -> ()
    }
    return
  }
}

// -----
module {
  func.func @merge_yielding_nested_if(%arg0: i1, %arg1: i1) -> (i32, f32, i32, i8) {
    %0 = "test.op"() : () -> i32
    %1 = "test.op1"() : () -> f32
    %2 = "test.op2"() : () -> i32
    %3 = "test.op3"() : () -> i8
    %4 = arith.andi %arg0, %arg1 : i1
    %5:2 = scf.if %4 -> (f32, i32) {
      %6 = "test.inop"() : () -> i32
      %7 = "test.inop1"() : () -> f32
      scf.yield %7, %6 : f32, i32
    } else {
      scf.yield %1, %2 : f32, i32
    }
    return %0, %5#0, %5#1, %3 : i32, f32, i32, i8
  }
}

// -----
module {
  func.func @merge_yielding_nested_if_nv1(%arg0: i1, %arg1: i1) {
    %0 = "test.op"() : () -> i32
    %1 = "test.op1"() : () -> f32
    %2 = arith.andi %arg0, %arg1 : i1
    scf.if %2 {
      %3 = "test.inop"() : () -> i32
      %4 = "test.inop1"() : () -> f32
    }
    return
  }
}

// -----
module {
  func.func @merge_yielding_nested_if_nv2(%arg0: i1, %arg1: i1) -> i32 {
    %0 = "test.op"() : () -> i32
    %1 = "test.op1"() : () -> i32
    %2 = arith.andi %arg0, %arg1 : i1
    %3 = arith.select %arg0, %0, %1 : i32
    scf.if %2 {
      "test.run"() : () -> ()
    }
    return %3 : i32
  }
}

// -----
module {
  func.func @merge_fail_yielding_nested_if(%arg0: i1, %arg1: i1) -> (i32, f32, i32, i8) {
    %0 = "test.op"() : () -> i32
    %1 = "test.op1"() : () -> f32
    %2 = "test.op2"() : () -> i32
    %3 = "test.op3"() : () -> i8
    %4:2 = scf.if %arg0 -> (f32, i32) {
      %5:2 = scf.if %arg1 -> (i32, f32) {
        %6 = "test.inop"() : () -> i32
        %7 = "test.inop1"() : () -> f32
        scf.yield %6, %7 : i32, f32
      } else {
        scf.yield %0, %1 : i32, f32
      }
      scf.yield %5#1, %5#0 : f32, i32
    } else {
      scf.yield %1, %2 : f32, i32
    }
    return %0, %4#0, %4#1, %3 : i32, f32, i32, i8
  }
}

// -----
module {
  func.func @if_condition_swap(%arg0: i1) -> index {
    %0 = scf.if %arg0 -> (index) {
      %1 = "test.origFalse"() : () -> index
      scf.yield %1 : index
    } else {
      %1 = "test.origTrue"() : () -> index
      scf.yield %1 : index
    }
    return %0 : index
  }
}

// -----
module {
  func.func @remove_zero_iteration_loop() {
    %0 = "test.init"() : () -> i32
    "test.consume"(%0) : (i32) -> ()
    return
  }
}

// -----
module {
  func.func @remove_while_zero_iteration_loop() -> i64 {
    %0 = "test.init"() : () -> i32
    %1 = "test.before"(%0) : (i32) -> i64
    return %1 : i64
  }
}

// -----
module {
  func.func @remove_zero_iteration_loop_vals(%arg0: index) {
    %0 = "test.init"() : () -> i32
    "test.consume"(%0) : (i32) -> ()
    return
  }
}

// -----
module {
  func.func @replace_single_iteration_loop_1() {
    %c42 = arith.constant 42 : index
    %0 = "test.init"() : () -> i32
    %1 = "test.op"(%c42, %0) : (index, i32) -> i32
    "test.consume"(%1) : (i32) -> ()
    return
  }
}

// -----
module {
  func.func @replace_single_iteration_loop_2() {
    %c5 = arith.constant 5 : index
    %0 = "test.init"() : () -> i32
    %1 = "test.op"(%c5, %0) : (index, i32) -> i32
    "test.consume"(%1) : (i32) -> ()
    return
  }
}

// -----
module {
  func.func @replace_single_iteration_loop_non_unit_step() {
    %c42 = arith.constant 42 : index
    %0 = "test.init"() : () -> i32
    %1 = "test.op"(%c42, %0) : (index, i32) -> i32
    "test.consume"(%1) : (i32) -> ()
    return
  }
}

// -----
module {
  func.func @replace_single_iteration_const_diff(%arg0: index) {
    %c2 = arith.constant 2 : index
    %0 = arith.muli %arg0, %c2 : index
    "test.consume"(%0) : (index) -> ()
    return
  }
}

// -----
module {
  func.func @replace_single_iteration_loop_unsigned_cmp() {
    %c0_i32 = arith.constant 0 : i32
    %c-100_i32 = arith.constant -100 : i32
    %c2147483647_i32 = arith.constant 2147483647 : i32
    %0 = "test.init"() : () -> i32
    %1 = scf.for unsigned %arg0 = %c0_i32 to %c-100_i32 step %c2147483647_i32 iter_args(%arg1 = %0) -> (i32)  : i32 {
      %2 = "test.op"(%arg0, %arg1) : (i32, i32) -> i32
      scf.yield %2 : i32
    }
    "test.consume"(%1) : (i32) -> ()
    return
  }
}

// -----
module {
  func.func @remove_empty_parallel_loop(%arg0: index, %arg1: index, %arg2: index) {
    %0 = "test.init"() : () -> f32
    "test.consume"(%0) : (f32) -> ()
    return
  }
}

// -----
module {
  func.func @fold_away_iter_with_no_use_and_yielded_input(%arg0: i32, %arg1: index, %arg2: index, %arg3: index) -> (i32, i32) {
    %c32_i32 = arith.constant 32 : i32
    %0 = scf.for %arg4 = %arg2 to %arg1 step %arg3 iter_args(%arg5 = %arg0) -> (i32) {
      %1 = arith.addi %arg5, %c32_i32 : i32
      scf.yield %1 : i32
    }
    return %0, %c32_i32 : i32, i32
  }
}

// -----
module {
  func.func @fold_away_iter_and_result_with_no_use(%arg0: i32, %arg1: index, %arg2: index, %arg3: index) -> i32 {
    %c32_i32 = arith.constant 32 : i32
    %0 = scf.for %arg4 = %arg2 to %arg1 step %arg3 iter_args(%arg5 = %arg0) -> (i32) {
      %1 = arith.addi %arg5, %c32_i32 : i32
      scf.yield %1 : i32
    }
    return %0 : i32
  }
}

// -----
module {
  func.func @replace_duplicate_iter_args(%arg0: index, %arg1: index, %arg2: index, %arg3: index, %arg4: index) -> (index, index, index, index) {
    %0:2 = scf.for %arg5 = %arg0 to %arg1 step %arg2 iter_args(%arg6 = %arg3, %arg7 = %arg4) -> (index, index) {
      %1 = arith.addi %arg6, %arg7 : index
      %2 = arith.addi %arg7, %arg6 : index
      scf.yield %1, %2 : index, index
    }
    return %0#0, %0#1, %0#1, %0#0 : index, index, index, index
  }
}

// -----
module {
  func.func @cond_prop(%arg0: i1) -> index {
    %0 = scf.if %arg0 -> (index) {
      %1 = "test.get_some_value1"() : () -> index
      scf.yield %1 : index
    } else {
      %1 = "test.get_some_value4"() : () -> index
      scf.yield %1 : index
    }
    return %0 : index
  }
}

// -----
module {
  func.func @cond_prop_then(%arg0: i1) {
    %true = arith.constant true
    scf.if %arg0 {
      "test.use"(%true) : (i1) -> ()
    }
    return
  }
}

// -----
module {
  func.func @cond_prop_else(%arg0: i1) {
    %false = arith.constant false
    scf.if %arg0 {
    } else {
      "test.use"(%false) : (i1) -> ()
    }
    return
  }
}

// -----
module {
  func.func @replace_if_with_cond1(%arg0: i1) -> (i32, i1) {
    %0 = scf.if %arg0 -> (i32) {
      %1 = "test.get_some_value"() : () -> i32
      scf.yield %1 : i32
    } else {
      %1 = "test.get_some_value"() : () -> i32
      scf.yield %1 : i32
    }
    return %0, %arg0 : i32, i1
  }
}

// -----
module {
  func.func @replace_if_with_cond2(%arg0: i1) -> (i32, i1) {
    %true = arith.constant true
    %0 = arith.xori %arg0, %true : i1
    %1 = scf.if %arg0 -> (i32) {
      %2 = "test.get_some_value"() : () -> i32
      scf.yield %2 : i32
    } else {
      %2 = "test.get_some_value"() : () -> i32
      scf.yield %2 : i32
    }
    return %1, %0 : i32, i1
  }
}

// -----
module {
  func.func @replace_if_with_cond3(%arg0: i1, %arg1: i64) -> (i32, i64) {
    %0 = scf.if %arg0 -> (i32) {
      %1 = "test.get_some_value"() : () -> i32
      scf.yield %1 : i32
    } else {
      %1 = "test.get_some_value"() : () -> i32
      scf.yield %1 : i32
    }
    return %0, %arg1 : i32, i64
  }
}

// -----
module {
  func.func @while_cond_true() -> i1 {
    %true = arith.constant true
    %0 = scf.while : () -> i1 {
      %1 = "test.condition"() : () -> i1
      scf.condition(%1) %1 : i1
    } do {
    ^bb0(%arg0: i1):
      "test.use"(%true) : (i1) -> ()
      scf.yield
    }
    return %0 : i1
  }
}

// -----
module {
  func.func @while_unused_result() -> i32 {
    %0 = scf.while : () -> i32 {
      %1 = "test.condition"() : () -> i1
      %2 = "test.get_some_value"() : () -> i32
      %3 = "test.get_some_value"() : () -> i64
      scf.condition(%1) %2 : i32
    } do {
    ^bb0(%arg0: i32):
      "test.use"(%arg0) : (i32) -> ()
      scf.yield
    }
    return %0 : i32
  }
}

// -----
module {
  func.func @while_cmp_lhs(%arg0: i32) {
    %false = arith.constant false
    %true = arith.constant true
    %0 = scf.while : () -> i32 {
      %1 = "test.val"() : () -> i32
      %2 = arith.cmpi ne, %1, %arg0 : i32
      scf.condition(%2) %1 : i32
    } do {
    ^bb0(%arg1: i32):
      "test.use"(%true, %false, %arg1) : (i1, i1, i32) -> ()
      scf.yield
    }
    return
  }
}

// -----
module {
  func.func @while_cmp_rhs(%arg0: i32) {
    %false = arith.constant false
    %true = arith.constant true
    %0 = scf.while : () -> i32 {
      %1 = "test.val"() : () -> i32
      %2 = arith.cmpi ne, %arg0, %1 : i32
      scf.condition(%2) %1 : i32
    } do {
    ^bb0(%arg1: i32):
      "test.use"(%true, %false, %arg1) : (i1, i1, i32) -> ()
      scf.yield
    }
    return
  }
}

// -----
module {
  func.func @while_duplicated_res() -> (i32, i32) {
    %0 = scf.while : () -> i32 {
      %1 = "test.val"() : () -> i32
      %2 = "test.condition"() : () -> i1
      scf.condition(%2) %1 : i32
    } do {
    ^bb0(%arg0: i32):
      "test.use"(%arg0, %arg0) : (i32, i32) -> ()
      scf.yield
    }
    return %0, %0 : i32, i32
  }
}

// -----
module {
  func.func @while_unused_arg1(%arg0: i32, %arg1: f64) -> i32 {
    %0 = scf.while (%arg2 = %arg0) : (i32) -> i32 {
      %1 = "test.condition"(%arg2) : (i32) -> i1
      scf.condition(%1) %arg2 : i32
    } do {
    ^bb0(%arg2: i32):
      %1 = "test.use"(%arg2) : (i32) -> i32
      scf.yield %1 : i32
    }
    return %0 : i32
  }
}

// -----
module {
  func.func @while_unused_arg2(%arg0: i32) -> i32 {
    %0 = scf.while : () -> i32 {
      %1 = "test.val"() : () -> i32
      %2 = "test.condition"() : () -> i1
      scf.condition(%2) %1 : i32
    } do {
    ^bb0(%arg1: i32):
      "test.use"(%arg1) : (i32) -> ()
      %1 = "test.val1"() : () -> i32
      scf.yield
    }
    return %0 : i32
  }
}

// -----
module {
  func.func @test_align_args() -> (i64, f32, i32) {
    %0 = "test.test"() : () -> f32
    %1 = "test.test"() : () -> i32
    %2 = "test.test"() : () -> i64
    %3:3 = scf.while (%arg0 = %0, %arg1 = %1, %arg2 = %2) : (f32, i32, i64) -> (f32, i32, i64) {
      %4 = "test.test"() : () -> i1
      scf.condition(%4) %arg0, %arg1, %arg2 : f32, i32, i64
    } do {
    ^bb0(%arg0: f32, %arg1: i32, %arg2: i64):
      %4 = "test.test"(%arg2) : (i64) -> f32
      %5 = "test.test"(%arg0) : (f32) -> i32
      %6 = "test.test"(%arg1) : (i32) -> i64
      scf.yield %4, %5, %6 : f32, i32, i64
    }
    return %3#2, %3#0, %3#1 : i64, f32, i32
  }
}

// -----
module {
  func.func @combineIfs(%arg0: i1, %arg1: i64) -> (i32, i32) {
    %0:2 = scf.if %arg0 -> (i32, i32) {
      %1 = "test.firstCodeTrue"() : () -> i32
      %2 = "test.secondCodeTrue"() : () -> i32
      scf.yield %1, %2 : i32, i32
    } else {
      %1 = "test.firstCodeFalse"() : () -> i32
      %2 = "test.secondCodeFalse"() : () -> i32
      scf.yield %1, %2 : i32, i32
    }
    return %0#0, %0#1 : i32, i32
  }
}

// -----
module {
  func.func @combineIfs2(%arg0: i1, %arg1: i64) -> i32 {
    %0 = scf.if %arg0 -> (i32) {
      "test.firstCodeTrue"() : () -> ()
      %1 = "test.secondCodeTrue"() : () -> i32
      scf.yield %1 : i32
    } else {
      %1 = "test.secondCodeFalse"() : () -> i32
      scf.yield %1 : i32
    }
    return %0 : i32
  }
}

// -----
module {
  func.func @combineIfs3(%arg0: i1, %arg1: i64) -> i32 {
    %0 = scf.if %arg0 -> (i32) {
      %1 = "test.firstCodeTrue"() : () -> i32
      "test.secondCodeTrue"() : () -> ()
      scf.yield %1 : i32
    } else {
      %1 = "test.firstCodeFalse"() : () -> i32
      scf.yield %1 : i32
    }
    return %0 : i32
  }
}

// -----
module {
  func.func @combineIfs4(%arg0: i1, %arg1: i64) {
    scf.if %arg0 {
      "test.firstCodeTrue"() : () -> ()
      "test.secondCodeTrue"() : () -> ()
    }
    return
  }
}

// -----
module {
  func.func @combineIfsUsed(%arg0: i1, %arg1: i64) -> (i32, i32) {
    %0:2 = scf.if %arg0 -> (i32, i32) {
      %1 = "test.firstCodeTrue"() : () -> i32
      %2 = "test.secondCodeTrue"(%1) : (i32) -> i32
      scf.yield %1, %2 : i32, i32
    } else {
      %1 = "test.firstCodeFalse"() : () -> i32
      %2 = "test.secondCodeFalse"(%1) : (i32) -> i32
      scf.yield %1, %2 : i32, i32
    }
    return %0#0, %0#1 : i32, i32
  }
}

// -----
module {
  func.func @combineIfsNot(%arg0: i1, %arg1: i64) {
    scf.if %arg0 {
      "test.firstCodeTrue"() : () -> ()
    } else {
      "test.secondCodeTrue"() : () -> ()
    }
    return
  }
}

// -----
module {
  func.func @combineIfsNot2(%arg0: i1, %arg1: i64) {
    scf.if %arg0 {
      "test.secondCodeTrue"() : () -> ()
    } else {
      "test.firstCodeTrue"() : () -> ()
    }
    return
  }
}

// -----
module {
  func.func @execute_region_under_func_no_inline() {
    "test.foo"() : () -> ()
    %0 = scf.execute_region -> i64 no_inline {
      %1 = "test.val"() : () -> i64
      scf.yield %1 : i64
    }
    "test.bar"(%0) : (i64) -> ()
    return
  }
}

// -----
module {
  func.func @func_execute_region_inline() {
    "test.foo"() : () -> ()
    %0 = "test.cmp"() : () -> i1
    cf.cond_br %0, ^bb1, ^bb2
  ^bb1:  // pred: ^bb0
    %1 = "test.val1"() : () -> i64
    cf.br ^bb3(%1 : i64)
  ^bb2:  // pred: ^bb0
    %2 = "test.val2"() : () -> i64
    cf.br ^bb3(%2 : i64)
  ^bb3(%3: i64):  // 2 preds: ^bb1, ^bb2
    "test.bar"(%3) : (i64) -> ()
    return
  }
}

// -----
module {
  func.func @func_execute_region_inline_multi_yield() {
    "test.foo"() : () -> ()
    %0 = "test.cmp"() : () -> i1
    cf.cond_br %0, ^bb1, ^bb2
  ^bb1:  // pred: ^bb0
    %1 = "test.val1"() : () -> i64
    cf.br ^bb3(%1 : i64)
  ^bb2:  // pred: ^bb0
    %2 = "test.val2"() : () -> i64
    cf.br ^bb3(%2 : i64)
  ^bb3(%3: i64):  // 2 preds: ^bb1, ^bb2
    "test.bar"(%3) : (i64) -> ()
    return
  }
}

// -----
module {
  func.func @index_switch_fold() -> (f32, f32) {
    %cst = arith.constant 1.000000e+00 : f32
    %cst_0 = arith.constant 4.200000e+01 : f32
    return %cst, %cst_0 : f32, f32
  }
}

// -----
module {
  func.func @index_switch_fold_no_res() {
    "test.op"() : () -> ()
    return
  }
}

// -----
module {
  func.func private @side_effect()
  func.func @iter_args_cycles(%arg0: index, %arg1: index, %arg2: index, %arg3: i32, %arg4: i64, %arg5: f32) -> (i32, i64, i32, i64, i64, f32) {
    scf.for %arg6 = %arg0 to %arg1 step %arg2 {
      func.call @side_effect() : () -> ()
    }
    return %arg3, %arg4, %arg3, %arg4, %arg4, %arg5 : i32, i64, i32, i64, i64, f32
  }
}

// -----
module {
  func.func private @side_effect(i32)
  func.func @iter_args_cycles_non_cycle_start(%arg0: index, %arg1: index, %arg2: index, %arg3: i32, %arg4: i32) -> (i32, i32, i32) {
    %0 = scf.for %arg5 = %arg0 to %arg1 step %arg2 iter_args(%arg6 = %arg3) -> (i32) {
      func.call @side_effect(%arg6) : (i32) -> ()
      scf.yield %arg4 : i32
    }
    return %0, %arg4, %arg4 : i32, i32, i32
  }
}

