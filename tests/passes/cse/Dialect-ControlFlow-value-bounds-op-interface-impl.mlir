module {
  func.func @no_crash_non_entry_block_arg(%arg0: index) -> index {
    %c0 = arith.constant 0 : index
    cf.br ^bb1(%c0 : index)
  ^bb1(%0: index):  // 2 preds: ^bb0, ^bb1
    %1 = "test.reify_bound"(%0) {type = "UB"} : (index) -> index
    "test.some_use"(%1) : (index) -> ()
    %2 = arith.cmpi slt, %0, %arg0 : index
    %3 = arith.addi %0, %c0 : index
    cf.cond_br %2, ^bb1(%3 : index), ^bb2
  ^bb2:  // pred: ^bb1
    return %0 : index
  }
}

