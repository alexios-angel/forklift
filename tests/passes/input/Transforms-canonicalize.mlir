module {
  func.func @test_subi_zero(%arg0: i32) -> i32 {
    %0 = arith.subi %arg0, %arg0 : i32
    return %0 : i32
  }
}

// -----
module {
  func.func @test_subi_zero_vector(%arg0: vector<4xi32>) -> vector<4xi32> {
    %0 = arith.subi %arg0, %arg0 : vector<4xi32>
    return %0 : vector<4xi32>
  }
}

// -----
module {
  func.func @test_subi_zero_tensor(%arg0: tensor<4x5xi32>) -> tensor<4x5xi32> {
    %0 = arith.subi %arg0, %arg0 : tensor<4x5xi32>
    return %0 : tensor<4x5xi32>
  }
}

// -----
module {
  func.func @test_commutative(%arg0: i32) -> (i32, i32) {
    %c42_i32 = arith.constant 42 : i32
    %0 = arith.addi %c42_i32, %arg0 : i32
    %1 = arith.subi %c42_i32, %arg0 : i32
    return %0, %1 : i32, i32
  }
}

// -----
module {
  func.func @addi_zero(%arg0: i32) -> i32 {
    %c0_i32 = arith.constant 0 : i32
    %0 = arith.addi %c0_i32, %arg0 : i32
    return %0 : i32
  }
}

// -----
module {
  func.func @addi_zero_index(%arg0: index) -> index {
    %c0 = arith.constant 0 : index
    %0 = arith.addi %c0, %arg0 : index
    return %0 : index
  }
}

// -----
module {
  func.func @addi_zero_vector(%arg0: vector<4xi32>) -> vector<4xi32> {
    %cst = arith.constant dense<0> : vector<4xi32>
    %0 = arith.addi %cst, %arg0 : vector<4xi32>
    return %0 : vector<4xi32>
  }
}

// -----
module {
  func.func @addi_zero_tensor(%arg0: tensor<4x5xi32>) -> tensor<4x5xi32> {
    %cst = arith.constant dense<0> : tensor<4x5xi32>
    %0 = arith.addi %arg0, %cst : tensor<4x5xi32>
    return %0 : tensor<4x5xi32>
  }
}

// -----
module {
  func.func @muli_zero(%arg0: i32) -> i32 {
    %c0_i32 = arith.constant 0 : i32
    %0 = arith.muli %c0_i32, %arg0 : i32
    return %0 : i32
  }
}

// -----
module {
  func.func @muli_zero_index(%arg0: index) -> index {
    %c0 = arith.constant 0 : index
    %0 = arith.muli %c0, %arg0 : index
    return %0 : index
  }
}

// -----
module {
  func.func @muli_zero_vector(%arg0: vector<4xi32>) -> vector<4xi32> {
    %cst = arith.constant dense<0> : vector<4xi32>
    %0 = arith.muli %cst, %arg0 : vector<4xi32>
    return %0 : vector<4xi32>
  }
}

// -----
module {
  func.func @muli_zero_tensor(%arg0: tensor<4x5xi32>) -> tensor<4x5xi32> {
    %cst = arith.constant dense<0> : tensor<4x5xi32>
    %0 = arith.muli %arg0, %cst : tensor<4x5xi32>
    return %0 : tensor<4x5xi32>
  }
}

// -----
module {
  func.func @muli_one(%arg0: i32) -> i32 {
    %c1_i32 = arith.constant 1 : i32
    %0 = arith.muli %c1_i32, %arg0 : i32
    return %0 : i32
  }
}

// -----
module {
  func.func @muli_one_index(%arg0: index) -> index {
    %c1 = arith.constant 1 : index
    %0 = arith.muli %c1, %arg0 : index
    return %0 : index
  }
}

// -----
module {
  func.func @muli_one_vector(%arg0: vector<4xi32>) -> vector<4xi32> {
    %cst = arith.constant dense<1> : vector<4xi32>
    %0 = arith.muli %cst, %arg0 : vector<4xi32>
    return %0 : vector<4xi32>
  }
}

// -----
module {
  func.func @muli_one_tensor(%arg0: tensor<4x5xi32>) -> tensor<4x5xi32> {
    %cst = arith.constant dense<1> : tensor<4x5xi32>
    %0 = arith.muli %arg0, %cst : tensor<4x5xi32>
    return %0 : tensor<4x5xi32>
  }
}

// -----
module {
  func.func @and_self(%arg0: i32) -> i32 {
    %0 = arith.andi %arg0, %arg0 : i32
    return %0 : i32
  }
}

// -----
module {
  func.func @and_self_vector(%arg0: vector<4xi32>) -> vector<4xi32> {
    %0 = arith.andi %arg0, %arg0 : vector<4xi32>
    return %0 : vector<4xi32>
  }
}

// -----
module {
  func.func @and_self_tensor(%arg0: tensor<4x5xi32>) -> tensor<4x5xi32> {
    %0 = arith.andi %arg0, %arg0 : tensor<4x5xi32>
    return %0 : tensor<4x5xi32>
  }
}

// -----
module {
  func.func @and_zero(%arg0: i32) -> i32 {
    %c0_i32 = arith.constant 0 : i32
    %0 = arith.andi %arg0, %c0_i32 : i32
    return %0 : i32
  }
}

// -----
module {
  func.func @and_zero_index(%arg0: index) -> index {
    %c0 = arith.constant 0 : index
    %0 = arith.andi %arg0, %c0 : index
    return %0 : index
  }
}

// -----
module {
  func.func @and_zero_vector(%arg0: vector<4xi32>) -> vector<4xi32> {
    %cst = arith.constant dense<0> : vector<4xi32>
    %0 = arith.andi %arg0, %cst : vector<4xi32>
    return %0 : vector<4xi32>
  }
}

// -----
module {
  func.func @and_zero_tensor(%arg0: tensor<4x5xi32>) -> tensor<4x5xi32> {
    %cst = arith.constant dense<0> : tensor<4x5xi32>
    %0 = arith.andi %arg0, %cst : tensor<4x5xi32>
    return %0 : tensor<4x5xi32>
  }
}

// -----
module {
  func.func @or_self(%arg0: i32) -> i32 {
    %0 = arith.ori %arg0, %arg0 : i32
    return %0 : i32
  }
}

// -----
module {
  func.func @or_self_vector(%arg0: vector<4xi32>) -> vector<4xi32> {
    %0 = arith.ori %arg0, %arg0 : vector<4xi32>
    return %0 : vector<4xi32>
  }
}

// -----
module {
  func.func @or_self_tensor(%arg0: tensor<4x5xi32>) -> tensor<4x5xi32> {
    %0 = arith.ori %arg0, %arg0 : tensor<4x5xi32>
    return %0 : tensor<4x5xi32>
  }
}

// -----
module {
  func.func @or_zero(%arg0: i32) -> i32 {
    %c0_i32 = arith.constant 0 : i32
    %0 = arith.ori %arg0, %c0_i32 : i32
    return %0 : i32
  }
}

// -----
module {
  func.func @or_zero_index(%arg0: index) -> index {
    %c0 = arith.constant 0 : index
    %0 = arith.ori %arg0, %c0 : index
    return %0 : index
  }
}

// -----
module {
  func.func @or_zero_vector(%arg0: vector<4xi32>) -> vector<4xi32> {
    %cst = arith.constant dense<0> : vector<4xi32>
    %0 = arith.ori %arg0, %cst : vector<4xi32>
    return %0 : vector<4xi32>
  }
}

// -----
module {
  func.func @or_zero_tensor(%arg0: tensor<4x5xi32>) -> tensor<4x5xi32> {
    %cst = arith.constant dense<0> : tensor<4x5xi32>
    %0 = arith.ori %arg0, %cst : tensor<4x5xi32>
    return %0 : tensor<4x5xi32>
  }
}

// -----
module {
  func.func @or_all_ones(%arg0: i1, %arg1: i4) -> (i1, i4) {
    %true = arith.constant true
    %c-1_i4 = arith.constant -1 : i4
    %0 = arith.ori %arg0, %true : i1
    %1 = arith.ori %arg1, %c-1_i4 : i4
    return %0, %1 : i1, i4
  }
}

// -----
module {
  func.func @xor_self(%arg0: i32) -> i32 {
    %0 = arith.xori %arg0, %arg0 : i32
    return %0 : i32
  }
}

// -----
module {
  func.func @xor_self_vector(%arg0: vector<4xi32>) -> vector<4xi32> {
    %0 = arith.xori %arg0, %arg0 : vector<4xi32>
    return %0 : vector<4xi32>
  }
}

// -----
module {
  func.func @xor_self_tensor(%arg0: tensor<4x5xi32>) -> tensor<4x5xi32> {
    %0 = arith.xori %arg0, %arg0 : tensor<4x5xi32>
    return %0 : tensor<4x5xi32>
  }
}

// -----
module {
  func.func @dead_block_elim() {
    builtin.module {
      func.func @nested() {
        return
      ^bb1:  // no predecessors
        return
      }
    }
    return
  }
}

// -----
module {
  func.func @merge_constants() -> (index, index) {
    %c42 = arith.constant 42 : index
    %c42_0 = arith.constant 42 : index
    return %c42, %c42_0 : index, index
  }
}

// -----
module {
  func.func @indirect_target() {
    return
  }
}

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
    %c42_0 = arith.constant 42 : index
    %4 = arith.remsi %c43, %c42_0 : index
    %c0_1 = arith.constant 0 : index
    %5 = arith.cmpi slt, %4, %c0_1 : index
    %6 = arith.addi %4, %c42_0 : index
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
    %c42_0 = arith.constant 42 : index
    %c0_1 = arith.constant 0 : index
    %c-1_2 = arith.constant -1 : index
    %6 = arith.cmpi slt, %c43, %c0_1 : index
    %7 = arith.subi %c-1_2, %c43 : index
    %8 = arith.select %6, %7, %c43 : index
    %9 = arith.divsi %8, %c42_0 : index
    %10 = arith.subi %c-1_2, %9 : index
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
    %c42_0 = arith.constant 42 : index
    %c0_1 = arith.constant 0 : index
    %c1_2 = arith.constant 1 : index
    %8 = arith.cmpi sle, %c43, %c0_1 : index
    %9 = arith.subi %c0_1, %c43 : index
    %10 = arith.subi %c43, %c1_2 : index
    %11 = arith.select %8, %9, %10 : index
    %12 = arith.divsi %11, %c42_0 : index
    %13 = arith.subi %c0_1, %12 : index
    %14 = arith.addi %12, %c1_2 : index
    %15 = arith.select %8, %13, %14 : index
    return %7, %15 : index, index
  }
}

// -----
module {
  func.func @index_cast(%arg0: i16) -> i16 {
    %0 = arith.index_cast %arg0 : i16 to index
    %1 = arith.index_cast %0 : index to i16
    return %1 : i16
  }
}

// -----
module {
  func.func @index_cast_fold() -> (i16, index) {
    %c4 = arith.constant 4 : index
    %0 = arith.index_cast %c4 : index to i16
    %c4_i16 = arith.constant 4 : i16
    %1 = arith.index_cast %c4_i16 : i16 to index
    return %0, %1 : i16, index
  }
}

// -----
module {
  func.func @divi_signed_by_one(%arg0: i32) -> i32 {
    %c1_i32 = arith.constant 1 : i32
    %0 = arith.divsi %arg0, %c1_i32 : i32
    return %0 : i32
  }
}

// -----
module {
  func.func @divi_unsigned_by_one(%arg0: i32) -> i32 {
    %c1_i32 = arith.constant 1 : i32
    %0 = arith.divui %arg0, %c1_i32 : i32
    return %0 : i32
  }
}

// -----
module {
  func.func @tensor_divi_signed_by_one(%arg0: tensor<4x5xi32>) -> tensor<4x5xi32> {
    %cst = arith.constant dense<1> : tensor<4x5xi32>
    %0 = arith.divsi %arg0, %cst : tensor<4x5xi32>
    return %0 : tensor<4x5xi32>
  }
}

// -----
module {
  func.func @tensor_divi_unsigned_by_one(%arg0: tensor<4x5xi32>) -> tensor<4x5xi32> {
    %cst = arith.constant dense<1> : tensor<4x5xi32>
    %0 = arith.divui %arg0, %cst : tensor<4x5xi32>
    return %0 : tensor<4x5xi32>
  }
}

// -----
module {
  func.func @arith.floordivsi_by_one(%arg0: i32) -> i32 {
    %c1_i32 = arith.constant 1 : i32
    %0 = arith.floordivsi %arg0, %c1_i32 : i32
    return %0 : i32
  }
}

// -----
module {
  func.func @tensor_arith.floordivsi_by_one(%arg0: tensor<4x5xi32>) -> tensor<4x5xi32> {
    %cst = arith.constant dense<1> : tensor<4x5xi32>
    %0 = arith.floordivsi %arg0, %cst : tensor<4x5xi32>
    return %0 : tensor<4x5xi32>
  }
}

// -----
module {
  func.func @arith.floordivsi_by_one_overflow() -> i64 {
    %c-1_i64 = arith.constant -1 : i64
    %c-9223372036854775808_i64 = arith.constant -9223372036854775808 : i64
    %0 = arith.floordivsi %c-9223372036854775808_i64, %c-1_i64 : i64
    return %0 : i64
  }
}

// -----
module {
  func.func @arith.ceildivsi_by_one(%arg0: i32) -> i32 {
    %c1_i32 = arith.constant 1 : i32
    %0 = arith.ceildivsi %arg0, %c1_i32 : i32
    return %0 : i32
  }
}

// -----
module {
  func.func @tensor_arith.ceildivsi_by_one(%arg0: tensor<4x5xi32>) -> tensor<4x5xi32> {
    %cst = arith.constant dense<1> : tensor<4x5xi32>
    %0 = arith.ceildivsi %arg0, %cst : tensor<4x5xi32>
    return %0 : tensor<4x5xi32>
  }
}

// -----
module {
  func.func @arith.ceildivui_by_one(%arg0: i32) -> i32 {
    %c1_i32 = arith.constant 1 : i32
    %0 = arith.ceildivui %arg0, %c1_i32 : i32
    return %0 : i32
  }
}

// -----
module {
  func.func @tensor_arith.ceildivui_by_one(%arg0: tensor<4x5xi32>) -> tensor<4x5xi32> {
    %cst = arith.constant dense<1> : tensor<4x5xi32>
    %0 = arith.ceildivui %arg0, %cst : tensor<4x5xi32>
    return %0 : tensor<4x5xi32>
  }
}

// -----
module {
  func.func @fold_trunci(%arg0: i1) -> i1 {
    %0 = arith.extui %arg0 : i1 to i8
    %1 = arith.trunci %0 : i8 to i1
    return %1 : i1
  }
}

// -----
module {
  func.func @fold_trunci_vector(%arg0: vector<4xi1>) -> vector<4xi1> {
    %0 = arith.extui %arg0 : vector<4xi1> to vector<4xi8>
    %1 = arith.trunci %0 : vector<4xi8> to vector<4xi1>
    return %1 : vector<4xi1>
  }
}

// -----
module {
  func.func @fold_trunci(%arg0: i1) -> i2 {
    %0 = arith.extui %arg0 : i1 to i8
    %1 = arith.trunci %0 : i8 to i2
    return %1 : i2
  }
}

// -----
module {
  func.func @fold_trunci_vector(%arg0: vector<4xi1>) -> vector<4xi2> {
    %0 = arith.extui %arg0 : vector<4xi1> to vector<4xi8>
    %1 = arith.trunci %0 : vector<4xi8> to vector<4xi2>
    return %1 : vector<4xi2>
  }
}

// -----
module {
  func.func @fold_trunci_sexti(%arg0: i1) -> i1 {
    %0 = arith.extsi %arg0 : i1 to i8
    %1 = arith.trunci %0 : i8 to i1
    return %1 : i1
  }
}

