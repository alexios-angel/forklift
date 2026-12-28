module {
  func.func @simple_addf() -> f32 {
    %cst = arith.constant 6.000000e+00 : f32
    return %cst : f32
  }
}

// -----
module {
  func.func @addf_splat_tensor() -> tensor<4xf32> {
    %cst = arith.constant dense<6.000000e+00> : tensor<4xf32>
    return %cst : tensor<4xf32>
  }
}

// -----
module {
  func.func @addf_dense_tensor() -> tensor<4xf32> {
    %cst = arith.constant dense<[3.000000e+00, 5.000000e+00, 7.000000e+00, 9.000000e+00]> : tensor<4xf32>
    return %cst : tensor<4xf32>
  }
}

// -----
module {
  func.func @addf_dense_and_splat_tensors() -> tensor<4xf32> {
    %cst = arith.constant dense<[3.000000e+00, 4.000000e+00, 5.000000e+00, 6.000000e+00]> : tensor<4xf32>
    return %cst : tensor<4xf32>
  }
}

// -----
module {
  func.func @simple_addi() -> i32 {
    %c6_i32 = arith.constant 6 : i32
    return %c6_i32 : i32
  }
}

// -----
module {
  func.func @simple_and(%arg0: i1, %arg1: i32) -> (i1, i32) {
    %c31_i32 = arith.constant 31 : i32
    %0 = arith.andi %arg1, %c31_i32 : i32
    return %arg0, %0 : i1, i32
  }
}

// -----
module {
  func.func @and_index(%arg0: index) -> index {
    %c31 = arith.constant 31 : index
    %0 = arith.andi %arg0, %c31 : index
    return %0 : index
  }
}

// -----
module {
  func.func @tensor_and(%arg0: tensor<2xi32>) -> tensor<2xi32> {
    %cst = arith.constant dense<31> : tensor<2xi32>
    %cst_0 = arith.constant dense<[31, -1]> : tensor<2xi32>
    %0 = arith.andi %arg0, %cst : tensor<2xi32>
    %1 = arith.andi %0, %cst_0 : tensor<2xi32>
    return %1 : tensor<2xi32>
  }
}

// -----
module {
  func.func @vector_and(%arg0: vector<2xi32>) -> vector<2xi32> {
    %cst = arith.constant dense<31> : vector<2xi32>
    %cst_0 = arith.constant dense<[31, -1]> : vector<2xi32>
    %0 = arith.andi %arg0, %cst : vector<2xi32>
    %1 = arith.andi %0, %cst_0 : vector<2xi32>
    return %1 : vector<2xi32>
  }
}

// -----
module {
  func.func @addi_splat_vector() -> vector<8xi32> {
    %cst = arith.constant dense<6> : vector<8xi32>
    return %cst : vector<8xi32>
  }
}

// -----
module {
  func.func @simple_subf() -> f32 {
    %cst = arith.constant 3.000000e+00 : f32
    return %cst : f32
  }
}

// -----
module {
  func.func @subf_splat_vector() -> vector<4xf32> {
    %cst = arith.constant dense<3.000000e+00> : vector<4xf32>
    return %cst : vector<4xf32>
  }
}

// -----
module {
  func.func @simple_subi(%arg0: i32) -> (i32, i32) {
    %c3_i32 = arith.constant 3 : i32
    return %c3_i32, %arg0 : i32, i32
  }
}

// -----
module {
  func.func @subi_splat_tensor() -> tensor<4xi32> {
    %cst = arith.constant dense<3> : tensor<4xi32>
    return %cst : tensor<4xi32>
  }
}

// -----
module {
  func.func @simple_mulf() -> f32 {
    %cst = arith.constant 6.750000e+00 : f32
    return %cst : f32
  }
}

// -----
module {
  func.func @mulf_splat_tensor() -> tensor<4xf32> {
    %cst = arith.constant dense<6.750000e+00> : tensor<4xf32>
    return %cst : tensor<4xf32>
  }
}

// -----
module {
  func.func @simple_divi_signed() -> (i32, i32, i32) {
    %c0_i32 = arith.constant 0 : i32
    %c6_i32 = arith.constant 6 : i32
    %c3_i32 = arith.constant 3 : i32
    %c-3_i32 = arith.constant -3 : i32
    %0 = arith.divsi %c6_i32, %c0_i32 : i32
    return %c3_i32, %c-3_i32, %0 : i32, i32, i32
  }
}

// -----
module {
  func.func @divi_signed_splat_tensor() -> (tensor<4xi32>, tensor<4xi32>, tensor<4xi32>) {
    %cst = arith.constant dense<0> : tensor<4xi32>
    %cst_0 = arith.constant dense<6> : tensor<4xi32>
    %cst_1 = arith.constant dense<3> : tensor<4xi32>
    %cst_2 = arith.constant dense<-3> : tensor<4xi32>
    %0 = arith.divsi %cst_0, %cst : tensor<4xi32>
    return %cst_1, %cst_2, %0 : tensor<4xi32>, tensor<4xi32>, tensor<4xi32>
  }
}

// -----
module {
  func.func @simple_divi_unsigned() -> (i32, i32, i32) {
    %c0_i32 = arith.constant 0 : i32
    %c6_i32 = arith.constant 6 : i32
    %c3_i32 = arith.constant 3 : i32
    %0 = arith.divui %c6_i32, %c0_i32 : i32
    return %c3_i32, %c0_i32, %0 : i32, i32, i32
  }
}

// -----
module {
  func.func @divi_unsigned_splat_tensor() -> (tensor<4xi32>, tensor<4xi32>, tensor<4xi32>) {
    %cst = arith.constant dense<0> : tensor<4xi32>
    %cst_0 = arith.constant dense<6> : tensor<4xi32>
    %cst_1 = arith.constant dense<3> : tensor<4xi32>
    %0 = arith.divui %cst_0, %cst : tensor<4xi32>
    return %cst_1, %cst, %0 : tensor<4xi32>, tensor<4xi32>, tensor<4xi32>
  }
}

// -----
module {
  func.func @simple_arith.floordivsi() -> (i32, i32, i32, i32, i32) {
    %c0_i32 = arith.constant 0 : i32
    %c7_i32 = arith.constant 7 : i32
    %c3_i32 = arith.constant 3 : i32
    %c-4_i32 = arith.constant -4 : i32
    %c-5_i32 = arith.constant -5 : i32
    %c6_i32 = arith.constant 6 : i32
    %0 = arith.floordivsi %c7_i32, %c0_i32 : i32
    return %c3_i32, %c-4_i32, %c-5_i32, %c6_i32, %0 : i32, i32, i32, i32, i32
  }
}

// -----
module {
  func.func @simple_arith.ceildivsi() -> (i32, i32, i32, i32, i32) {
    %c0_i32 = arith.constant 0 : i32
    %c7_i32 = arith.constant 7 : i32
    %c4_i32 = arith.constant 4 : i32
    %c-3_i32 = arith.constant -3 : i32
    %c-4_i32 = arith.constant -4 : i32
    %c8_i32 = arith.constant 8 : i32
    %0 = arith.ceildivsi %c7_i32, %c0_i32 : i32
    return %c4_i32, %c-3_i32, %c-4_i32, %c8_i32, %0 : i32, i32, i32, i32, i32
  }
}

// -----
module {
  func.func @simple_arith.ceildivsi_overflow() -> (i8, i16, i32) {
    %c-2147483648_i32 = arith.constant -2147483648 : i32
    %c7_i32 = arith.constant 7 : i32
    %c-32768_i16 = arith.constant -32768 : i16
    %c7_i16 = arith.constant 7 : i16
    %c7_i8 = arith.constant 7 : i8
    %c-128_i8 = arith.constant -128 : i8
    %0 = arith.ceildivsi %c-128_i8, %c7_i8 : i8
    %1 = arith.ceildivsi %c-32768_i16, %c7_i16 : i16
    %2 = arith.ceildivsi %c-2147483648_i32, %c7_i32 : i32
    return %0, %1, %2 : i8, i16, i32
  }
}

// -----
module {
  func.func @simple_arith.ceildivui() -> (i32, i32, i32, i32, i32) {
    %c0_i32 = arith.constant 0 : i32
    %c7_i32 = arith.constant 7 : i32
    %c4_i32 = arith.constant 4 : i32
    %c1_i32 = arith.constant 1 : i32
    %c2147483644_i32 = arith.constant 2147483644 : i32
    %0 = arith.ceildivui %c7_i32, %c0_i32 : i32
    return %c4_i32, %c1_i32, %c2147483644_i32, %c1_i32, %0 : i32, i32, i32, i32, i32
  }
}

// -----
module {
  func.func @simple_arith.remsi(%arg0: i32) -> (i32, i32, i32) {
    %c1_i32 = arith.constant 1 : i32
    %c0_i32 = arith.constant 0 : i32
    return %c1_i32, %c1_i32, %c0_i32 : i32, i32, i32
  }
}

// -----
module {
  func.func @simple_arith.remui(%arg0: i32) -> (i32, i32, i32) {
    %c1_i32 = arith.constant 1 : i32
    %c5_i32 = arith.constant 5 : i32
    %c0_i32 = arith.constant 0 : i32
    return %c1_i32, %c5_i32, %c0_i32 : i32, i32, i32
  }
}

// -----
module {
  func.func @muli() -> i32 {
    %c8_i32 = arith.constant 8 : i32
    return %c8_i32 : i32
  }
}

// -----
module {
  func.func @muli_splat_vector() -> vector<4xi32> {
    %cst = arith.constant dense<8> : vector<4xi32>
    return %cst : vector<4xi32>
  }
}

// -----
module {
  func.func @cmpi() -> (i1, i1, i1, i1, i1, i1, i1, i1, i1, i1) {
    %false = arith.constant false
    %true = arith.constant true
    return %false, %true, %false, %false, %true, %true, %true, %true, %false, %false : i1, i1, i1, i1, i1, i1, i1, i1, i1, i1
  }
}

// -----
module {
  func.func @cmpf_normal_numbers() -> (i1, i1, i1, i1, i1, i1, i1, i1, i1, i1, i1, i1, i1, i1, i1, i1) {
    %false = arith.constant false
    %true = arith.constant true
    return %false, %false, %true, %true, %false, %false, %true, %true, %false, %true, %true, %false, %false, %true, %false, %true : i1, i1, i1, i1, i1, i1, i1, i1, i1, i1, i1, i1, i1, i1, i1, i1
  }
}

// -----
module {
  func.func @cmpf_nan() -> (i1, i1, i1, i1, i1, i1, i1, i1, i1, i1, i1, i1, i1, i1, i1, i1) {
    %false = arith.constant false
    %true = arith.constant true
    return %false, %false, %false, %false, %false, %false, %false, %false, %true, %true, %true, %true, %true, %true, %true, %true : i1, i1, i1, i1, i1, i1, i1, i1, i1, i1, i1, i1, i1, i1, i1, i1
  }
}

// -----
module {
  func.func @cmpf_inf() -> (i1, i1, i1, i1, i1, i1, i1, i1, i1, i1, i1, i1, i1, i1, i1, i1) {
    %false = arith.constant false
    %true = arith.constant true
    return %false, %false, %false, %false, %true, %true, %true, %true, %false, %false, %false, %true, %true, %true, %false, %true : i1, i1, i1, i1, i1, i1, i1, i1, i1, i1, i1, i1, i1, i1, i1, i1
  }
}

// -----
module {
  func.func @nested_isolated_region() {
    builtin.module {
      func.func @isolated_op() {
        %c2_i32 = arith.constant 2 : i32
        "foo.yield"(%c2_i32) : (i32) -> ()
      }
    }
    "foo.unknown_region"() ({
      %c2_i32 = arith.constant 2 : i32
      "foo.yield"(%c2_i32) : (i32) -> ()
    }) : () -> ()
    return
  }
}

// -----
module {
  func.func @custom_insertion_position() {
    "test.one_region_op"() ({
      %c2_i32 = arith.constant 2 : i32
      "foo.yield"(%c2_i32) : (i32) -> ()
    }) : () -> ()
    return
  }
}

