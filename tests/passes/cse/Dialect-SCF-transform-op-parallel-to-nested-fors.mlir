module {
  func.func private @callee(index, index)
  func.func @two_iters(%arg0: index, %arg1: index, %arg2: index, %arg3: index, %arg4: index, %arg5: index) {
    scf.parallel (%arg6, %arg7) = (%arg0, %arg1) to (%arg2, %arg3) step (%arg4, %arg5) {
      func.call @callee(%arg6, %arg7) : (index, index) -> ()
      scf.reduce 
    }
    return
  }
}

// -----
module {
  func.func private @callee(index, index)
  func.func @repeated(%arg0: index, %arg1: index, %arg2: index, %arg3: index, %arg4: index, %arg5: index) {
    scf.parallel (%arg6, %arg7) = (%arg0, %arg1) to (%arg2, %arg3) step (%arg4, %arg5) {
      func.call @callee(%arg6, %arg7) : (index, index) -> ()
      scf.reduce 
    }
    scf.parallel (%arg6, %arg7) = (%arg0, %arg1) to (%arg2, %arg3) step (%arg4, %arg5) {
      func.call @callee(%arg6, %arg7) : (index, index) -> ()
      scf.reduce 
    }
    return
  }
}

