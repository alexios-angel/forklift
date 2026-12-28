module {
  func.func private @fabsf()
  func.func @E() {
    call @fabsf() : () -> ()
    return
  }
}

