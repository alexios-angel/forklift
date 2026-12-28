module {
  func.func private @use(index)
  func.func private @use_i64(i64)
  func.func private @use_index(index)
  func.func @addi_extui_i8(%arg0: i8, %arg1: i8) -> i32 {
    %0 = arith.extui %arg0 : i8 to i32
    %1 = arith.extui %arg1 : i8 to i32
    %2 = arith.addi %0, %1 : i32
    return %2 : i32
  }
}

// -----
module {
  func.func private @use(index)
  func.func private @use_i64(i64)
  func.func private @use_index(index)
  func.func @addi_mixed_ext_i8(%arg0: i8, %arg1: i8) -> i32 {
    %0 = arith.extsi %arg0 : i8 to i32
    %1 = arith.extui %arg1 : i8 to i32
    %2 = arith.addi %0, %1 : i32
    return %2 : i32
  }
}

// -----
module {
  func.func private @use(index)
  func.func private @use_i64(i64)
  func.func private @use_index(index)
  func.func @addi_extsi_i16(%arg0: i8, %arg1: i8) -> i16 {
    %0 = arith.extsi %arg0 : i8 to i16
    %1 = arith.extsi %arg1 : i8 to i16
    %2 = arith.addi %0, %1 : i16
    return %2 : i16
  }
}

// -----
module {
  func.func private @use(index)
  func.func private @use_i64(i64)
  func.func private @use_index(index)
  func.func @subi_extui_i8(%arg0: i8, %arg1: i8) -> i32 {
    %0 = arith.extui %arg0 : i8 to i32
    %1 = arith.extui %arg1 : i8 to i32
    %2 = arith.subi %0, %1 : i32
    return %2 : i32
  }
}

// -----
module {
  func.func private @use(index)
  func.func private @use_i64(i64)
  func.func private @use_index(index)
  func.func @subi_mixed_ext_i8(%arg0: i8, %arg1: i8) -> i32 {
    %0 = arith.extsi %arg0 : i8 to i32
    %1 = arith.extui %arg1 : i8 to i32
    %2 = arith.subi %0, %1 : i32
    return %2 : i32
  }
}

// -----
module {
  func.func private @use(index)
  func.func private @use_i64(i64)
  func.func private @use_index(index)
  func.func @muli_extui_i8(%arg0: i8, %arg1: i8) -> i32 {
    %0 = arith.extui %arg0 : i8 to i32
    %1 = arith.extui %arg1 : i8 to i32
    %2 = arith.muli %0, %1 : i32
    return %2 : i32
  }
}

// -----
module {
  func.func private @use(index)
  func.func private @use_i64(i64)
  func.func private @use_index(index)
  func.func @muli_extsi_i32(%arg0: i16, %arg1: i16) -> i32 {
    %0 = arith.extsi %arg0 : i16 to i32
    %1 = arith.extsi %arg1 : i16 to i32
    %2 = arith.muli %0, %1 : i32
    return %2 : i32
  }
}

// -----
module {
  func.func private @use(index)
  func.func private @use_i64(i64)
  func.func private @use_index(index)
  func.func @muli_mixed_ext_i8(%arg0: i8, %arg1: i8) -> i32 {
    %0 = arith.extsi %arg0 : i8 to i32
    %1 = arith.extui %arg1 : i8 to i32
    %2 = arith.muli %0, %1 : i32
    return %2 : i32
  }
}

// -----
module {
  func.func private @use(index)
  func.func private @use_i64(i64)
  func.func private @use_index(index)
  func.func @i32_overflows_to_index(%arg0: i32) -> index {
    %c0_i32 = arith.constant 0 : i32
    %c4 = arith.constant 4 : index
    %0 = arith.maxsi %arg0, %c0_i32 : i32
    %1 = arith.index_castui %0 : i32 to index
    %2 = arith.muli %1, %c4 : index
    return %2 : index
  }
}

// -----
module {
  func.func private @use(index)
  func.func private @use_i64(i64)
  func.func private @use_index(index)
  func.func @i32_overflows_to_i64(%arg0: i32) -> i64 {
    %c0_i32 = arith.constant 0 : i32
    %c4_i64 = arith.constant 4 : i64
    %0 = arith.maxsi %arg0, %c0_i32 : i32
    %1 = arith.extui %0 : i32 to i64
    %2 = arith.muli %1, %c4_i64 : i64
    return %2 : i64
  }
}

// -----
module {
  func.func private @use(index)
  func.func private @use_i64(i64)
  func.func private @use_index(index)
  func.func @zero_element_tensor_constant() -> tensor<2x0xi32> {
    %cst = arith.constant dense<> : tensor<2x0xi32>
    return %cst : tensor<2x0xi32>
  }
}

