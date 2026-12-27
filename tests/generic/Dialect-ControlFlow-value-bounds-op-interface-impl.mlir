"builtin.module"() ({
  "func.func"() <{function_type = (index) -> index, sym_name = "no_crash_non_entry_block_arg"}> ({
  ^bb0(%arg0: index):
    %0 = "arith.constant"() <{value = 0 : index}> : () -> index
    "cf.br"(%0)[^bb1] : (index) -> ()
  ^bb1(%1: index):  // 2 preds: ^bb0, ^bb1
    %2 = "test.reify_bound"(%1) {type = "UB"} : (index) -> index
    "test.some_use"(%2) : (index) -> ()
    %3 = "arith.cmpi"(%1, %arg0) <{predicate = 2 : i64}> : (index, index) -> i1
    %4 = "arith.addi"(%1, %0) <{overflowFlags = #arith.overflow<none>}> : (index, index) -> index
    "cf.cond_br"(%3, %4)[^bb1, ^bb2] <{operandSegmentSizes = array<i32: 1, 1, 0>}> : (i1, index) -> ()
  ^bb2:  // pred: ^bb1
    "func.return"(%1) : (index) -> ()
  }) : () -> ()
}) : () -> ()

