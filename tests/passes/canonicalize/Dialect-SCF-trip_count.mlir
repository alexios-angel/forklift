module {
  func.func @trip_count_index_zero_to_zero(%arg0: i32, %arg1: i32) -> i32 {
    return %arg0 : i32
  }
}

// -----
module {
  func.func @trip_count_index_zero_to_zero_step_dyn(%arg0: i32, %arg1: i32, %arg2: index) -> i32 {
    return %arg0 : i32
  }
}

// -----
module {
  func.func @trip_count_i32_zero_to_zero(%arg0: i32, %arg1: i32) -> i32 {
    return %arg0 : i32
  }
}

// -----
module {
  func.func @trip_count_i32_zero_to_zero_step_dyn(%arg0: i32, %arg1: i32, %arg2: i32) -> i32 {
    return %arg0 : i32
  }
}

// -----
module {
  func.func @trip_count_index_one_to_zero(%arg0: i32, %arg1: i32) -> i32 {
    return %arg0 : i32
  }
}

// -----
module {
  func.func @trip_count_i32_one_to_zero(%arg0: i32, %arg1: i32) -> i32 {
    return %arg0 : i32
  }
}

// -----
module {
  func.func @trip_count_i32_one_to_zero_dyn_step(%arg0: i32, %arg1: i32, %arg2: i32) -> i32 {
    return %arg0 : i32
  }
}

// -----
module {
  func.func @trip_count_index_negative_step(%arg0: i32, %arg1: i32) -> i32 {
    return %arg0 : i32
  }
}

// -----
module {
  func.func @trip_count_i32_negative_step(%arg0: i32, %arg1: i32) -> i32 {
    return %arg0 : i32
  }
}

// -----
module {
  func.func @trip_count_index_negative_step_unsigned_loop(%arg0: i32, %arg1: i32) -> i32 {
    return %arg0 : i32
  }
}

// -----
module {
  func.func @trip_count_i32_negative_step_unsigned_loop(%arg0: i32, %arg1: i32) -> i32 {
    return %arg0 : i32
  }
}

// -----
module {
  func.func @trip_count_index_normal_loop(%arg0: i32, %arg1: i32) -> i32 {
    return %arg1 : i32
  }
}

// -----
module {
  func.func @trip_count_i32_normal_loop(%arg0: i32, %arg1: i32) -> i32 {
    return %arg1 : i32
  }
}

// -----
module {
  func.func @trip_count_index_signed_crossing_zero(%arg0: i32, %arg1: i32) -> i32 {
    return %arg1 : i32
  }
}

// -----
module {
  func.func @trip_count_i32_signed_crossing_zero(%arg0: i32, %arg1: i32) -> i32 {
    return %arg1 : i32
  }
}

// -----
module {
  func.func @trip_count_index_unsigned_crossing_zero(%arg0: i32, %arg1: i32) -> i32 {
    return %arg0 : i32
  }
}

// -----
module {
  func.func @trip_count_i32_unsigned_crossing_zero(%arg0: i32, %arg1: i32) -> i32 {
    return %arg0 : i32
  }
}

// -----
module {
  func.func @trip_count_i32_unsigned_crossing_zero_dyn_step(%arg0: i32, %arg1: i32, %arg2: i32) -> i32 {
    return %arg0 : i32
  }
}

// -----
module {
  func.func @trip_count_index_negative_bounds_signed(%arg0: i32, %arg1: i32) -> i32 {
    return %arg1 : i32
  }
}

// -----
module {
  func.func @trip_count_i32_negative_bounds_signed(%arg0: i32, %arg1: i32) -> i32 {
    return %arg1 : i32
  }
}

// -----
module {
  func.func @trip_count_index_negative_bounds_unsigned(%arg0: i32, %arg1: i32) -> i32 {
    return %arg1 : i32
  }
}

// -----
module {
  func.func @trip_count_i32_negative_bounds_unsigned(%arg0: i32, %arg1: i32) -> i32 {
    return %arg1 : i32
  }
}

// -----
module {
  func.func @trip_count_index_overflow_signed(%arg0: i32, %arg1: i32) -> i32 {
    return %arg1 : i32
  }
}

// -----
module {
  func.func @trip_count_i32_overflow_signed(%arg0: i32, %arg1: i32) -> i32 {
    return %arg0 : i32
  }
}

// -----
module {
  func.func @trip_count_i32_overflow_signed_dyn_step(%arg0: i32, %arg1: i32, %arg2: i32) -> i32 {
    return %arg0 : i32
  }
}

// -----
module {
  func.func @trip_count_index_overflow_unsigned(%arg0: i32, %arg1: i32) -> i32 {
    return %arg1 : i32
  }
}

// -----
module {
  func.func @trip_count_i32_overflow_unsigned(%arg0: i32, %arg1: i32) -> i32 {
    return %arg1 : i32
  }
}

// -----
module {
  func.func @trip_count_index_overflow_64bit_signed(%arg0: i32, %arg1: i32) -> i32 {
    return %arg0 : i32
  }
}

// -----
module {
  func.func @trip_count_i64_overflow_64bit_signed(%arg0: i32, %arg1: i32) -> i32 {
    return %arg0 : i32
  }
}

// -----
module {
  func.func @trip_count_index_overflow_64bit_unsigned(%arg0: i32, %arg1: i32) -> i32 {
    return %arg1 : i32
  }
}

// -----
module {
  func.func @trip_count_i32_overflow_64bit_unsigned(%arg0: i32, %arg1: i32) -> i32 {
    return %arg1 : i32
  }
}

// -----
module {
  func.func @trip_count_step_greater_than_iteration() -> i32 {
    %c16_i32 = arith.constant 16 : i32
    return %c16_i32 : i32
  }
}

// -----
module {
  func.func @trip_count_arith_add(%arg0: i32) -> i32 {
    %c0_i32 = arith.constant 0 : i32
    %c4_i32 = arith.constant 4 : i32
    %c16_i32 = arith.constant 16 : i32
    %0 = arith.addi %arg0, %c16_i32 : i32
    %1 = scf.for %arg1 = %arg0 to %0 step %c4_i32 iter_args(%arg2 = %c0_i32) -> (i32)  : i32 {
      scf.yield %arg1 : i32
    }
    return %1 : i32
  }
}

// -----
module {
  func.func @trip_count_arith_add_negative(%arg0: i32) -> i32 {
    %c0_i32 = arith.constant 0 : i32
    %c4_i32 = arith.constant 4 : i32
    %c-16_i32 = arith.constant -16 : i32
    %0 = arith.addi %arg0, %c-16_i32 : i32
    %1 = scf.for %arg1 = %arg0 to %0 step %c4_i32 iter_args(%arg2 = %c0_i32) -> (i32)  : i32 {
      scf.yield %arg1 : i32
    }
    return %1 : i32
  }
}

// -----
module {
  func.func @trip_count_arith_add_nsw_loop_signed(%arg0: i32) -> i32 {
    %c0_i32 = arith.constant 0 : i32
    %c4_i32 = arith.constant 4 : i32
    %c16_i32 = arith.constant 16 : i32
    %0 = arith.addi %arg0, %c16_i32 overflow<nsw> : i32
    %1 = scf.for %arg1 = %arg0 to %0 step %c4_i32 iter_args(%arg2 = %c0_i32) -> (i32)  : i32 {
      scf.yield %arg1 : i32
    }
    return %1 : i32
  }
}

// -----
module {
  func.func @trip_count_arith_add_negative_nsw_loop_signed(%arg0: i32) -> i32 {
    %c0_i32 = arith.constant 0 : i32
    return %c0_i32 : i32
  }
}

// -----
module {
  func.func @trip_count_arith_add_negative_nsw_loop_signed_step_dyn(%arg0: i32, %arg1: i32) -> i32 {
    %c0_i32 = arith.constant 0 : i32
    return %c0_i32 : i32
  }
}

// -----
module {
  func.func @trip_count_arith_add_nsw_loop_unsigned(%arg0: i32) -> i32 {
    %c0_i32 = arith.constant 0 : i32
    %c4_i32 = arith.constant 4 : i32
    %c16_i32 = arith.constant 16 : i32
    %0 = arith.addi %arg0, %c16_i32 overflow<nsw> : i32
    %1 = scf.for unsigned %arg1 = %arg0 to %0 step %c4_i32 iter_args(%arg2 = %c0_i32) -> (i32)  : i32 {
      scf.yield %arg1 : i32
    }
    return %1 : i32
  }
}

// -----
module {
  func.func @trip_count_arith_add_negative_nsw_loop_unsigned(%arg0: i32) -> i32 {
    %c0_i32 = arith.constant 0 : i32
    %c4_i32 = arith.constant 4 : i32
    %c-16_i32 = arith.constant -16 : i32
    %0 = arith.addi %arg0, %c-16_i32 overflow<nsw> : i32
    %1 = scf.for unsigned %arg1 = %arg0 to %0 step %c4_i32 iter_args(%arg2 = %c0_i32) -> (i32)  : i32 {
      scf.yield %arg1 : i32
    }
    return %1 : i32
  }
}

// -----
module {
  func.func @trip_count_arith_add_nuw_loop_signed(%arg0: i32) -> i32 {
    %c0_i32 = arith.constant 0 : i32
    %c4_i32 = arith.constant 4 : i32
    %c16_i32 = arith.constant 16 : i32
    %0 = arith.addi %arg0, %c16_i32 overflow<nuw> : i32
    %1 = scf.for %arg1 = %arg0 to %0 step %c4_i32 iter_args(%arg2 = %c0_i32) -> (i32)  : i32 {
      scf.yield %arg1 : i32
    }
    return %1 : i32
  }
}

// -----
module {
  func.func @trip_count_arith_add_negative_nuw_loop_signed(%arg0: i32) -> i32 {
    %c0_i32 = arith.constant 0 : i32
    %c4_i32 = arith.constant 4 : i32
    %c-16_i32 = arith.constant -16 : i32
    %0 = arith.addi %arg0, %c-16_i32 overflow<nuw> : i32
    %1 = scf.for %arg1 = %arg0 to %0 step %c4_i32 iter_args(%arg2 = %c0_i32) -> (i32)  : i32 {
      scf.yield %arg1 : i32
    }
    return %1 : i32
  }
}

// -----
module {
  func.func @trip_count_arith_add_nuw_loop_unsigned(%arg0: i32) -> i32 {
    %c0_i32 = arith.constant 0 : i32
    %c4_i32 = arith.constant 4 : i32
    %c16_i32 = arith.constant 16 : i32
    %0 = arith.addi %arg0, %c16_i32 overflow<nuw> : i32
    %1 = scf.for unsigned %arg1 = %arg0 to %0 step %c4_i32 iter_args(%arg2 = %c0_i32) -> (i32)  : i32 {
      scf.yield %arg1 : i32
    }
    return %1 : i32
  }
}

// -----
module {
  func.func @trip_count_arith_add_negative_nuw_loop_unsigned(%arg0: i32) -> i32 {
    %c0_i32 = arith.constant 0 : i32
    return %c0_i32 : i32
  }
}

// -----
module {
  func.func @trip_count_arith_add_negative_nuw_loop_unsigned_step_dyn(%arg0: i32, %arg1: i32) -> i32 {
    %c0_i32 = arith.constant 0 : i32
    return %c0_i32 : i32
  }
}

// -----
module {
  func.func @trip_count_arith_add_nuw_loop_unsigned_invalid(%arg0: i32, %arg1: i32) -> i32 {
    %c0_i32 = arith.constant 0 : i32
    %c4_i32 = arith.constant 4 : i32
    %c16_i32 = arith.constant 16 : i32
    %0 = arith.addi %arg1, %c16_i32 overflow<nuw> : i32
    %1 = scf.for unsigned %arg2 = %arg0 to %0 step %c4_i32 iter_args(%arg3 = %c0_i32) -> (i32)  : i32 {
      scf.yield %arg2 : i32
    }
    return %1 : i32
  }
}

// -----
module {
  func.func @trip_count_i8_unsigned_full_range(%arg0: i32, %arg1: i32) -> i32 {
    return %arg1 : i32
  }
}

// -----
module {
  func.func @trip_count_i8_unsigned_partial_range(%arg0: i32, %arg1: i32) -> i32 {
    return %arg1 : i32
  }
}

// -----
module {
  func.func @trip_count_i8_unsigned_high_range(%arg0: i32, %arg1: i32) -> i32 {
    return %arg1 : i32
  }
}

// -----
module {
  func.func @trip_count_i8_signed_crossing_zero(%arg0: i32, %arg1: i32) -> i32 {
    return %arg1 : i32
  }
}

// -----
module {
  func.func @trip_count_i8_signed_overflow_fix(%arg0: i32, %arg1: i32) -> i32 {
    return %arg1 : i32
  }
}

// -----
module {
  func.func @trip_count_i16_unsigned_full_range(%arg0: i32, %arg1: i32) -> i32 {
    return %arg1 : i32
  }
}

// -----
module {
  func.func @trip_count_i8_unsigned_step_2(%arg0: i32, %arg1: i32) -> i32 {
    return %arg1 : i32
  }
}

