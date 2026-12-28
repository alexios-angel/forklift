// the same
// -----
// the same
// -----
module {
  func.func private @callee(index, index, index, index)
  func.func @nested(%arg0: index, %arg1: index, %arg2: index, %arg3: index, %arg4: index, %arg5: index, %arg6: index, %arg7: index, %arg8: index, %arg9: index, %arg10: index, %arg11: index) {
    scf.parallel (%arg12, %arg13, %arg14, %arg15) = (%arg0, %arg1, %arg2, %arg3) to (%arg4, %arg5, %arg6, %arg7) step (%arg8, %arg9, %arg10, %arg11) {
      func.call @callee(%arg12, %arg13, %arg14, %arg15) : (index, index, index, index) -> ()
      scf.reduce 
    }
    return
  }
}

// -----
// the same
