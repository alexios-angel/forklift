!tuple = tuple<i32, i32, i32, i32, i32, i32, i32, i32, i32, i32, i32, i32, i32, i32, i32, i32, i32, i32, i32, i32, i32, i32, i32, i32, i32, i32, i32, i32, i32, i32, i32, i32, i32, i32, i32, i32, i32, i32, i32, i32, i32, i32>
!tuple1 = tuple<!test.smpla, !test.smpla, !test.smpla, !test.smpla, !test.smpla, !test.smpla, !test.smpla, !test.smpla, !test.smpla, !test.smpla, !test.smpla, !test.smpla, !test.smpla, !test.smpla, !test.smpla, !test.smpla, !test.smpla, !test.smpla>
#loc = loc("nested")
#loc1 = loc("test.mlir":10:8)
#loc2 = loc(fused<#loc>[#loc1])
"builtin.module"() ({
  "test.op"() {alias_test = "alias_test:dot_in_name"} : () -> ()
  "test.op"() {alias_test = "alias_test:trailing_digit"} : () -> ()
  "test.op"() {alias_test = "alias_test:prefixed_digit"} : () -> ()
  "test.op"() {alias_test = "alias_test:prefixed_symbol"} : () -> ()
  "test.op"() {alias_test = ["alias_test:trailing_digit_conflict_a", "alias_test:trailing_digit_conflict_b", "alias_test:trailing_digit_conflict_c", "alias_test:trailing_digit_conflict_d", "alias_test:trailing_digit_conflict_e", "alias_test:trailing_digit_conflict_f", "alias_test:trailing_digit_conflict_g", "alias_test:trailing_digit_conflict_h"]} : () -> ()
  %0 = "test.op"() {alias_test = "alias_test:large_tuple"} : () -> !tuple
  %1 = "test.op"() {alias_test = "alias_test:large_tuple"} : () -> !tuple1
  %2 = "test.op"() : () -> tensor<32xf32, "alias_test:tensor_encoding">
  %3 = "test.op"() : () -> tensor<32x!test.int<unsigned, 8>>
  "test.op"() {alias_test = #loc2} : () -> ()
}) : () -> ()

// -----
!tuple = tuple<i32, i32, i32, i32, i32, i32, i32, i32, i32, i32, i32, i32, i32, i32, i32, i32, i32, i32, i32, i32, i32, i32, i32, i32, i32, i32, i32, i32, i32, i32, i32, i32, i32, i32, i32, i32, i32, i32, i32, i32, i32, i32, i32>
#loc = loc("test.mlir":10:8)
#loc1 = loc(fused<!tuple>[#loc])
"builtin.module"() ({
  "test.op"() {alias_test = #loc1} : () -> ()
}) : () -> ()

// -----
"builtin.module"() ({
  "test.op"() {alias_test = #test.attr_with_self_type_param : !test.int<unsigned, 8>} : () -> ()
}) : () -> ()

// -----
#loc = loc("test.mlir":10:8)
#loc1 = loc(fused<memref<1xi32>>[#loc])
"builtin.module"() ({
  "test.op"() {alias_test = #loc1} : () -> ()
}) : () -> ()

// -----
"builtin.module"() ({
  "test.op"() {attr = #test.conditional_alias<"hello">} : () -> ()
  "test.op"() {attr = #test.conditional_alias<"alias_test:tensor_encoding">} : () -> ()
  "test.op"() {attr = #test.conditional_alias<#unalias_me>} : () -> ()
  "test.op"() {attr = #test.conditional_alias<#keep_aliased>} : () -> ()
}) : () -> ()

// -----
#loc = loc("test.mlir":1:1)
#loc1 = loc(fused<#test.conditional_alias<#keep_aliased>>[#loc])
"builtin.module"() ({
  "test.op"() {attr = #loc1} : () -> ()
}) : () -> ()

// -----
"builtin.module"() ({
  "test.op"() {alias_test = #test.nested_alias<"alias_test:trailing_digit_conflict_other", #test.nested_alias<"alias_test:trailing_digit_conflict_base">>} : () -> ()
  "test.op"() {alias_test = #test.nested_alias<"alias_test:trailing_digit_conflict_base_conflict", #test.nested_alias<"alias_test:trailing_digit_conflict_base1">>} : () -> ()
}) : () -> ()

