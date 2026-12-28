module {
  func.func private @external() -> i8
  func.func @not_with_maybe_overflow(%arg0: i32) -> (i32, i32, i32, i32, i32, i32, i64, i1, i1, i1, i1) {
    %c2147483647_i32 = arith.constant 2147483647 : i32
    %c1_i32 = arith.constant 1 : i32
    %c4_i32 = arith.constant 4 : i32
    %0 = arith.minui %arg0, %c2147483647_i32 : i32
    %1 = arith.addi %0, %c1_i32 : i32
    %2 = arith.divsi %1, %c4_i32 : i32
    %3 = arith.ceildivsi %1, %c4_i32 : i32
    %4 = arith.floordivsi %1, %c4_i32 : i32
    %5 = arith.remsi %1, %c4_i32 : i32
    %6 = arith.minsi %1, %c4_i32 : i32
    %7 = arith.maxsi %1, %c4_i32 : i32
    %8 = arith.extsi %1 : i32 to i64
    %9 = arith.cmpi sle, %1, %c4_i32 : i32
    %10 = arith.cmpi slt, %1, %c4_i32 : i32
    %11 = arith.cmpi sge, %1, %c4_i32 : i32
    %12 = arith.cmpi sgt, %1, %c4_i32 : i32
    return %2, %3, %4, %5, %6, %7, %8, %9, %10, %11, %12 : i32, i32, i32, i32, i32, i32, i64, i1, i1, i1, i1
  }
}

// -----
module {
  func.func private @external() -> i8
  func.func @yes_with_no_overflow(%arg0: i32) -> (i32, i32, i32, i32, i32, i32, i64, i1, i1, i1, i1) {
    %c2147483646_i32 = arith.constant 2147483646 : i32
    %c1_i32 = arith.constant 1 : i32
    %c4_i32 = arith.constant 4 : i32
    %0 = arith.minui %arg0, %c2147483646_i32 : i32
    %1 = arith.addi %0, %c1_i32 : i32
    %2 = arith.divsi %1, %c4_i32 : i32
    %3 = arith.ceildivsi %1, %c4_i32 : i32
    %4 = arith.floordivsi %1, %c4_i32 : i32
    %5 = arith.remsi %1, %c4_i32 : i32
    %6 = arith.minsi %1, %c4_i32 : i32
    %7 = arith.maxsi %1, %c4_i32 : i32
    %8 = arith.extsi %1 : i32 to i64
    %9 = arith.cmpi sle, %1, %c4_i32 : i32
    %10 = arith.cmpi slt, %1, %c4_i32 : i32
    %11 = arith.cmpi sge, %1, %c4_i32 : i32
    %12 = arith.cmpi sgt, %1, %c4_i32 : i32
    return %2, %3, %4, %5, %6, %7, %8, %9, %10, %11, %12 : i32, i32, i32, i32, i32, i32, i64, i1, i1, i1, i1
  }
}

// -----
module {
  func.func private @external() -> i8
  func.func @dead_code() -> i8 {
    %0 = call @external() : () -> i8
    %1 = arith.floordivsi %0, %0 : i8
    return %1 : i8
  }
}

// -----
module {
  func.func private @external() -> i8
  func.func @no_integer_or_index(%arg0: vector<1xi32>) -> vector<1xi1> {
    %cst = arith.constant dense<0> : vector<1xi32>
    %0 = arith.cmpi slt, %cst, %arg0 : vector<1xi32>
    return %0 : vector<1xi1>
  }
}

