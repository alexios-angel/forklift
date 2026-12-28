module {
  func.func private @callee(index, index)
  func.func @two_iters(%arg0: index, %arg1: index) {
    scf.forall (%arg2, %arg3) in (%arg0, %arg1) {
      func.call @callee(%arg2, %arg3) : (index, index) -> ()
    }
    return
  }
}

// -----
module {
  func.func private @callee(index, index)
  func.func @repeated(%arg0: index, %arg1: index) {
    scf.forall (%arg2, %arg3) in (%arg0, %arg1) {
      func.call @callee(%arg2, %arg3) : (index, index) -> ()
    }
    scf.forall (%arg2, %arg3) in (%arg0, %arg1) {
      func.call @callee(%arg2, %arg3) : (index, index) -> ()
    }
    return
  }
}

// -----
module {
  func.func private @callee(index, index)
  func.func @repeated(%arg0: index, %arg1: index) {
    scf.forall (%arg2, %arg3) in (%arg0, %arg1) {
      func.call @callee(%arg2, %arg3) : (index, index) -> ()
    }
    return
  }
}

