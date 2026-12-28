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
    %6 = arith.cmpi sgt, %4, %c-1 : index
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
// the same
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
module {
  func.func @ceil_divui(%arg0: index) -> i1 {
    %c1 = arith.constant 1 : index
    %c3 = arith.constant 3 : index
    %c4 = arith.constant 4 : index
    %0 = arith.minui %arg0, %c3 : index
    %1 = arith.maxui %0, %c1 : index
    %2 = arith.ceildivui %1, %c4 : index
    %3 = arith.cmpi eq, %2, %c1 : index
    %4 = arith.ceildivui %0, %c4 : index
    %5 = arith.cmpi eq, %4, %c1 : index
    %6 = arith.andi %3, %5 : i1
    return %6 : i1
  }
}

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
    %0 = arith.minui %arg0, %c7_i64 : i64
    %1 = arith.minui %arg1, %c15_i64 : i64
    %2 = arith.xori %0, %1 : i64
    %3 = arith.cmpi sgt, %2, %c15_i64 : i64
    return %3 : i1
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
  func.func @index_cast(%arg0: index) -> i1 {
    %c-2147483648 = arith.constant -2147483648 : index
    %0 = arith.index_cast %arg0 : index to i32
    %1 = arith.index_cast %0 : i32 to index
    %2 = arith.cmpi sge, %1, %c-2147483648 : index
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
  func.func @select_union(%arg0: index, %arg1: i1) -> i1 {
    %c64 = arith.constant 64 : index
    %c100 = arith.constant 100 : index
    %c128 = arith.constant 128 : index
    %c192 = arith.constant 192 : index
    %0 = arith.remui %arg0, %c64 : index
    %1 = arith.addi %0, %c128 : index
    %2 = arith.select %arg1, %0, %1 : index
    %3 = arith.cmpi slt, %2, %c192 : index
    %4 = arith.cmpi ne, %2, %c100 : index
    %5 = arith.andi %3, %4 : i1
    return %5 : i1
  }
}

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
module {
  func.func @trunc_catches_overflow(%arg0: i16) -> i1 {
    %c130_i16 = arith.constant 130 : i16
    %c0_i8 = arith.constant 0 : i8
    %0 = arith.minui %arg0, %c130_i16 : i16
    %1 = arith.trunci %0 : i16 to i8
    %2 = arith.cmpi sge, %1, %c0_i8 : i8
    %3 = arith.cmpi uge, %1, %c0_i8 : i8
    %4 = arith.andi %2, %3 : i1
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
