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
// the same
// -----
// the same
// -----
module {
  func.func @merge_constants() -> (index, index) {
    %c42 = arith.constant 42 : index
    return %c42, %c42 : index, index
  }
}

// -----
// the same
// -----
module {
  func.func @lowered_affine_mod() -> (index, index) {
    %c-43 = arith.constant -43 : index
    %c42 = arith.constant 42 : index
    %0 = arith.remsi %c-43, %c42 : index
    %c0 = arith.constant 0 : index
    %1 = arith.cmpi slt, %0, %c0 : index
    %2 = arith.addi %0, %c42 : index
    %3 = arith.select %1, %2, %0 : index
    %c43 = arith.constant 43 : index
    %4 = arith.remsi %c43, %c42 : index
    %5 = arith.cmpi slt, %4, %c0 : index
    %6 = arith.addi %4, %c42 : index
    %7 = arith.select %5, %6, %4 : index
    return %3, %7 : index, index
  }
}

// -----
module {
  func.func @lowered_affine_floordiv() -> (index, index) {
    %c-43 = arith.constant -43 : index
    %c42 = arith.constant 42 : index
    %c0 = arith.constant 0 : index
    %c-1 = arith.constant -1 : index
    %0 = arith.cmpi slt, %c-43, %c0 : index
    %1 = arith.subi %c-1, %c-43 : index
    %2 = arith.select %0, %1, %c-43 : index
    %3 = arith.divsi %2, %c42 : index
    %4 = arith.subi %c-1, %3 : index
    %5 = arith.select %0, %4, %3 : index
    %c43 = arith.constant 43 : index
    %6 = arith.cmpi slt, %c43, %c0 : index
    %7 = arith.subi %c-1, %c43 : index
    %8 = arith.select %6, %7, %c43 : index
    %9 = arith.divsi %8, %c42 : index
    %10 = arith.subi %c-1, %9 : index
    %11 = arith.select %6, %10, %9 : index
    return %5, %11 : index, index
  }
}

// -----
module {
  func.func @lowered_affine_ceildiv() -> (index, index) {
    %c-43 = arith.constant -43 : index
    %c42 = arith.constant 42 : index
    %c0 = arith.constant 0 : index
    %c1 = arith.constant 1 : index
    %0 = arith.cmpi sle, %c-43, %c0 : index
    %1 = arith.subi %c0, %c-43 : index
    %2 = arith.subi %c-43, %c1 : index
    %3 = arith.select %0, %1, %2 : index
    %4 = arith.divsi %3, %c42 : index
    %5 = arith.subi %c0, %4 : index
    %6 = arith.addi %4, %c1 : index
    %7 = arith.select %0, %5, %6 : index
    %c43 = arith.constant 43 : index
    %8 = arith.cmpi sle, %c43, %c0 : index
    %9 = arith.subi %c0, %c43 : index
    %10 = arith.subi %c43, %c1 : index
    %11 = arith.select %8, %9, %10 : index
    %12 = arith.divsi %11, %c42 : index
    %13 = arith.subi %c0, %12 : index
    %14 = arith.addi %12, %c1 : index
    %15 = arith.select %8, %13, %14 : index
    return %7, %15 : index, index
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
