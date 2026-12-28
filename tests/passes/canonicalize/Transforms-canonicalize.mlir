module {
  func.func @test_subi_zero(%arg0: i32) -> i32 {
    %c0_i32 = arith.constant 0 : i32
    return %c0_i32 : i32
  }
}

// -----
module {
  func.func @test_subi_zero_vector(%arg0: vector<4xi32>) -> vector<4xi32> {
    %cst = arith.constant dense<0> : vector<4xi32>
    return %cst : vector<4xi32>
  }
}

// -----
module {
  func.func @test_subi_zero_tensor(%arg0: tensor<4x5xi32>) -> tensor<4x5xi32> {
    %cst = arith.constant dense<0> : tensor<4x5xi32>
    return %cst : tensor<4x5xi32>
  }
}

// -----
module {
  func.func @test_commutative(%arg0: i32) -> (i32, i32) {
    %c42_i32 = arith.constant 42 : i32
    %0 = arith.addi %arg0, %c42_i32 : i32
    %1 = arith.subi %c42_i32, %arg0 : i32
    return %0, %1 : i32, i32
  }
}

// -----
module {
  func.func @addi_zero(%arg0: i32) -> i32 {
    return %arg0 : i32
  }
}

// -----
module {
  func.func @addi_zero_index(%arg0: index) -> index {
    return %arg0 : index
  }
}

// -----
module {
  func.func @addi_zero_vector(%arg0: vector<4xi32>) -> vector<4xi32> {
    return %arg0 : vector<4xi32>
  }
}

// -----
module {
  func.func @addi_zero_tensor(%arg0: tensor<4x5xi32>) -> tensor<4x5xi32> {
    return %arg0 : tensor<4x5xi32>
  }
}

// -----
module {
  func.func @muli_zero(%arg0: i32) -> i32 {
    %c0_i32 = arith.constant 0 : i32
    return %c0_i32 : i32
  }
}

// -----
module {
  func.func @muli_zero_index(%arg0: index) -> index {
    %c0 = arith.constant 0 : index
    return %c0 : index
  }
}

// -----
module {
  func.func @muli_zero_vector(%arg0: vector<4xi32>) -> vector<4xi32> {
    %cst = arith.constant dense<0> : vector<4xi32>
    return %cst : vector<4xi32>
  }
}

// -----
module {
  func.func @muli_zero_tensor(%arg0: tensor<4x5xi32>) -> tensor<4x5xi32> {
    %cst = arith.constant dense<0> : tensor<4x5xi32>
    return %cst : tensor<4x5xi32>
  }
}

// -----
module {
  func.func @muli_one(%arg0: i32) -> i32 {
    return %arg0 : i32
  }
}

// -----
module {
  func.func @muli_one_index(%arg0: index) -> index {
    return %arg0 : index
  }
}

// -----
module {
  func.func @muli_one_vector(%arg0: vector<4xi32>) -> vector<4xi32> {
    return %arg0 : vector<4xi32>
  }
}

// -----
module {
  func.func @muli_one_tensor(%arg0: tensor<4x5xi32>) -> tensor<4x5xi32> {
    return %arg0 : tensor<4x5xi32>
  }
}

// -----
module {
  func.func @and_self(%arg0: i32) -> i32 {
    return %arg0 : i32
  }
}

// -----
module {
  func.func @and_self_vector(%arg0: vector<4xi32>) -> vector<4xi32> {
    return %arg0 : vector<4xi32>
  }
}

// -----
module {
  func.func @and_self_tensor(%arg0: tensor<4x5xi32>) -> tensor<4x5xi32> {
    return %arg0 : tensor<4x5xi32>
  }
}

// -----
module {
  func.func @and_zero(%arg0: i32) -> i32 {
    %c0_i32 = arith.constant 0 : i32
    return %c0_i32 : i32
  }
}

// -----
module {
  func.func @and_zero_index(%arg0: index) -> index {
    %c0 = arith.constant 0 : index
    return %c0 : index
  }
}

// -----
module {
  func.func @and_zero_vector(%arg0: vector<4xi32>) -> vector<4xi32> {
    %cst = arith.constant dense<0> : vector<4xi32>
    return %cst : vector<4xi32>
  }
}

// -----
module {
  func.func @and_zero_tensor(%arg0: tensor<4x5xi32>) -> tensor<4x5xi32> {
    %cst = arith.constant dense<0> : tensor<4x5xi32>
    return %cst : tensor<4x5xi32>
  }
}

// -----
module {
  func.func @or_self(%arg0: i32) -> i32 {
    return %arg0 : i32
  }
}

// -----
module {
  func.func @or_self_vector(%arg0: vector<4xi32>) -> vector<4xi32> {
    return %arg0 : vector<4xi32>
  }
}

// -----
module {
  func.func @or_self_tensor(%arg0: tensor<4x5xi32>) -> tensor<4x5xi32> {
    return %arg0 : tensor<4x5xi32>
  }
}

// -----
module {
  func.func @or_zero(%arg0: i32) -> i32 {
    return %arg0 : i32
  }
}

// -----
module {
  func.func @or_zero_index(%arg0: index) -> index {
    return %arg0 : index
  }
}

// -----
module {
  func.func @or_zero_vector(%arg0: vector<4xi32>) -> vector<4xi32> {
    return %arg0 : vector<4xi32>
  }
}

// -----
module {
  func.func @or_zero_tensor(%arg0: tensor<4x5xi32>) -> tensor<4x5xi32> {
    return %arg0 : tensor<4x5xi32>
  }
}

// -----
module {
  func.func @or_all_ones(%arg0: i1, %arg1: i4) -> (i1, i4) {
    %true = arith.constant true
    %c-1_i4 = arith.constant -1 : i4
    return %true, %c-1_i4 : i1, i4
  }
}

// -----
module {
  func.func @xor_self(%arg0: i32) -> i32 {
    %c0_i32 = arith.constant 0 : i32
    return %c0_i32 : i32
  }
}

// -----
module {
  func.func @xor_self_vector(%arg0: vector<4xi32>) -> vector<4xi32> {
    %cst = arith.constant dense<0> : vector<4xi32>
    return %cst : vector<4xi32>
  }
}

// -----
module {
  func.func @xor_self_tensor(%arg0: tensor<4x5xi32>) -> tensor<4x5xi32> {
    %cst = arith.constant dense<0> : tensor<4x5xi32>
    return %cst : tensor<4x5xi32>
  }
}

// -----
module {
  func.func @dead_block_elim() {
    builtin.module {
      func.func @nested() {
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
    return %c42, %c42 : index, index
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
    %c41 = arith.constant 41 : index
    %c1 = arith.constant 1 : index
    return %c41, %c1 : index, index
  }
}

// -----
module {
  func.func @lowered_affine_floordiv() -> (index, index) {
    %c-2 = arith.constant -2 : index
    %c1 = arith.constant 1 : index
    return %c-2, %c1 : index, index
  }
}

// -----
module {
  func.func @lowered_affine_ceildiv() -> (index, index) {
    %c-1 = arith.constant -1 : index
    %c2 = arith.constant 2 : index
    return %c-1, %c2 : index, index
  }
}

// -----
module {
  func.func @index_cast(%arg0: i16) -> i16 {
    return %arg0 : i16
  }
}

// -----
module {
  func.func @index_cast_fold() -> (i16, index) {
    %c4_i16 = arith.constant 4 : i16
    %c4 = arith.constant 4 : index
    return %c4_i16, %c4 : i16, index
  }
}

// -----
module {
  func.func @divi_signed_by_one(%arg0: i32) -> i32 {
    return %arg0 : i32
  }
}

// -----
module {
  func.func @divi_unsigned_by_one(%arg0: i32) -> i32 {
    return %arg0 : i32
  }
}

// -----
module {
  func.func @tensor_divi_signed_by_one(%arg0: tensor<4x5xi32>) -> tensor<4x5xi32> {
    return %arg0 : tensor<4x5xi32>
  }
}

// -----
module {
  func.func @tensor_divi_unsigned_by_one(%arg0: tensor<4x5xi32>) -> tensor<4x5xi32> {
    return %arg0 : tensor<4x5xi32>
  }
}

// -----
module {
  func.func @arith.floordivsi_by_one(%arg0: i32) -> i32 {
    return %arg0 : i32
  }
}

// -----
module {
  func.func @tensor_arith.floordivsi_by_one(%arg0: tensor<4x5xi32>) -> tensor<4x5xi32> {
    return %arg0 : tensor<4x5xi32>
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
    return %arg0 : i32
  }
}

// -----
module {
  func.func @tensor_arith.ceildivsi_by_one(%arg0: tensor<4x5xi32>) -> tensor<4x5xi32> {
    return %arg0 : tensor<4x5xi32>
  }
}

// -----
module {
  func.func @arith.ceildivui_by_one(%arg0: i32) -> i32 {
    return %arg0 : i32
  }
}

// -----
module {
  func.func @tensor_arith.ceildivui_by_one(%arg0: tensor<4x5xi32>) -> tensor<4x5xi32> {
    return %arg0 : tensor<4x5xi32>
  }
}

// -----
module {
  func.func @fold_trunci(%arg0: i1) -> i1 {
    return %arg0 : i1
  }
}

// -----
module {
  func.func @fold_trunci_vector(%arg0: vector<4xi1>) -> vector<4xi1> {
    return %arg0 : vector<4xi1>
  }
}

// -----
module {
  func.func @fold_trunci(%arg0: i1) -> i2 {
    %0 = arith.extui %arg0 : i1 to i2
    return %0 : i2
  }
}

// -----
module {
  func.func @fold_trunci_vector(%arg0: vector<4xi1>) -> vector<4xi2> {
    %0 = arith.extui %arg0 : vector<4xi1> to vector<4xi2>
    return %0 : vector<4xi2>
  }
}

// -----
module {
  func.func @fold_trunci_sexti(%arg0: i1) -> i1 {
    return %arg0 : i1
  }
}

