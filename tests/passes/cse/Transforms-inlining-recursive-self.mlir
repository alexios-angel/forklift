module {
  func.func @b1() {
    call @b1() : () -> ()
    call @b1() : () -> ()
    return
  }
}

