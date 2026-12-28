// the same
// -----
// the same
// -----
// the same
// -----
module {
  func.func @multiply_negatives(%arg0: index, %arg1: index) -> i1 {
    %c2 = arith.constant 2 : index
    %c3 = arith.constant 3 : index
    %c-1 = arith.constant -1 : index
    %c-4 = arith.constant -4 : index
    %c-12 = arith.constant -12 : index
    %0 = arith.maxsi %arg0, %c2 : index
    %1 = arith.minsi %0, %c3 : index
    %2 = arith.minsi %arg1, %c-1 : index
    %3 = arith.maxsi %2, %c-4 : index
    %4 = arith.muli %1, %3 : index
    %5 = arith.cmpi slt, %4, %c-12 : index
    %6 = arith.cmpi slt, %c-1, %4 : index
    %7 = arith.ori %5, %6 : i1
    return %7 : i1
  }
}

// -----
// the same
// -----
// the same
// -----
// the same
// -----
module {
  func.func @while_false(%arg0: index) -> index {
    %c0 = arith.constant 0 : index
    %c2 = arith.constant 2 : index
    %0 = arith.divui %arg0, %c2 : index
    %1 = scf.while (%arg1 = %0) : (index) -> index {
      %2 = arith.cmpi slt, %arg1, %c0 : index
      scf.condition(%2) %arg1 : index
    } do {
    ^bb0(%arg1: index):
      scf.yield %c2 : index
    }
    return %1 : index
  }
}

// -----
module {
  func.func @div_bounds_positive(%arg0: index) -> i1 {
    %c0 = arith.constant 0 : index
    %c2 = arith.constant 2 : index
    %c4 = arith.constant 4 : index
    %0 = arith.maxsi %arg0, %c2 : index
    %1 = arith.divsi %c4, %0 : index
    %2 = arith.divui %c4, %0 : index
    %3 = arith.cmpi sge, %1, %c0 : index
    %4 = arith.cmpi sle, %1, %c2 : index
    %5 = arith.cmpi sge, %2, %c0 : index
    %6 = arith.andi %3, %4 : i1
    %7 = arith.andi %6, %5 : i1
    %8 = arith.andi %7, %4 : i1
    return %8 : i1
  }
}

// -----
// the same
// -----
module {
  func.func @div_zero_undefined(%arg0: index) -> i1 {
    %c1 = arith.constant 1 : index
    %c4 = arith.constant 4 : index
    %0 = arith.andi %arg0, %c1 : index
    %1 = arith.divui %c4, %0 : index
    %2 = arith.cmpi ule, %1, %c4 : index
    return %2 : i1
  }
}

// -----
// the same
// -----
// the same
// -----
// the same
// -----
// the same
// -----
module {
  func.func @floor_divsi(%arg0: index) -> i1 {
    %c4 = arith.constant 4 : index
    %c-1 = arith.constant -1 : index
    %c-4 = arith.constant -4 : index
    %0 = arith.minsi %arg0, %c-1 : index
    %1 = arith.maxsi %0, %c-4 : index
    %2 = arith.floordivsi %1, %c4 : index
    %3 = arith.cmpi eq, %2, %c-1 : index
    return %3 : i1
  }
}

// -----
// the same
// -----
// the same
// -----
module {
  func.func @remsi_base(%arg0: index, %arg1: index) -> i1 {
    %c0 = arith.constant 0 : index
    %c2 = arith.constant 2 : index
    %c4 = arith.constant 4 : index
    %c-4 = arith.constant -4 : index
    %0 = arith.minsi %arg1, %c4 : index
    %1 = arith.maxsi %0, %c2 : index
    %2 = arith.remsi %arg0, %1 : index
    %3 = arith.cmpi sgt, %2, %c-4 : index
    %4 = arith.cmpi slt, %2, %c4 : index
    %5 = arith.cmpi sge, %2, %c0 : index
    %6 = arith.andi %3, %4 : i1
    %7 = arith.andi %5, %6 : i1
    return %7 : i1
  }
}

// -----
module {
  func.func @remsi_positive(%arg0: index, %arg1: index) -> i1 {
    %c0 = arith.constant 0 : index
    %c2 = arith.constant 2 : index
    %c4 = arith.constant 4 : index
    %0 = arith.minsi %arg1, %c4 : index
    %1 = arith.maxsi %0, %c2 : index
    %2 = arith.maxsi %arg0, %c0 : index
    %3 = arith.remsi %2, %1 : index
    %4 = arith.cmpi sge, %3, %c0 : index
    %5 = arith.cmpi slt, %3, %c4 : index
    %6 = arith.andi %4, %5 : i1
    return %6 : i1
  }
}

// -----
// the same
// -----
// the same
// -----
// the same
// -----
// the same
// -----
// the same
// -----
// the same
// -----
// the same
// -----
module {
  func.func @xori(%arg0: i64, %arg1: i64) -> i1 {
    %c7_i64 = arith.constant 7 : i64
    %c15_i64 = arith.constant 15 : i64
    %true = arith.constant true
    %0 = arith.minui %arg0, %c7_i64 : i64
    %1 = arith.minui %arg1, %c15_i64 : i64
    %2 = arith.xori %0, %1 : i64
    %3 = arith.cmpi sle, %2, %c15_i64 : i64
    %4 = arith.xori %3, %true : i1
    return %4 : i1
  }
}

// -----
// the same
// -----
// the same
// -----
// the same
// -----
// the same
// -----
// the same
// -----
// the same
// -----
// the same
// -----
// the same
// -----
// the same
// -----
// the same
// -----
// the same
// -----
module {
  func.func @loop_bound_not_inferred_with_branch(%arg0: index, %arg1: i1) -> i1 {
    %c0 = arith.constant 0 : index
    %c1 = arith.constant 1 : index
    %c4 = arith.constant 4 : index
    cf.br ^bb2(%c0 : index)
  ^bb1(%0: index):  // pred: ^bb2
    %1 = arith.addi %0, %c1 : index
    cf.br ^bb2(%1 : index)
  ^bb2(%2: index):  // 2 preds: ^bb0, ^bb1
    %3 = arith.cmpi ult, %2, %c4 : index
    cf.cond_br %3, ^bb1(%2 : index), ^bb3(%2 : index)
  ^bb3(%4: index):  // pred: ^bb2
    %5 = arith.cmpi sge, %4, %c0 : index
    %6 = arith.cmpi slt, %4, %c4 : index
    %7 = arith.andi %5, %6 : i1
    return %7 : i1
  }
}

// -----
// the same
// -----
// the same
// -----
// the same
// -----
// the same
// -----
// the same
