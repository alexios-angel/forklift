// the same
// -----
// the same
// -----
// the same
// -----
// the same
// -----
// the same
// -----
// the same
// -----
// the same
// -----
module {
  func.func @ite(%arg0: i1, %arg1: f32, %arg2: f32) -> f32 {
    %0 = arith.select %arg0, %arg1, %arg2 : f32
    return %0 : f32
  }
}

// -----
module {
  func.func @also_ite(%arg0: i1, %arg1: f32, %arg2: f32) -> f32 {
    %0 = arith.select %arg0, %arg1, %arg2 : f32
    return %0 : f32
  }
}

// -----
module {
  func.func @reverse_ite(%arg0: i1, %arg1: f32, %arg2: f32) -> f32 {
    %0 = arith.select %arg0, %arg2, %arg1 : f32
    return %0 : f32
  }
}

// -----
module {
  func.func @deep_tree(%arg0: i1, %arg1: i1, %arg2: i1, %arg3: i1, %arg4: f32, %arg5: f32) -> f32 {
    %0 = scf.if %arg0 -> (f32) {
      %1 = scf.if %arg1 -> (f32) {
        %2 = scf.if %arg2 -> (f32) {
          %3 = arith.select %arg3, %arg4, %arg5 : f32
          scf.yield %3 : f32
        } else {
          %3 = arith.select %arg3, %arg5, %arg4 : f32
          scf.yield %3 : f32
        }
        scf.yield %2 : f32
      } else {
        %2 = scf.if %arg2 -> (f32) {
          %3 = arith.select %arg3, %arg5, %arg4 : f32
          scf.yield %3 : f32
        } else {
          %3 = arith.select %arg3, %arg4, %arg5 : f32
          scf.yield %3 : f32
        }
        scf.yield %2 : f32
      }
      scf.yield %1 : f32
    } else {
      %1 = scf.if %arg1 -> (f32) {
        %2 = scf.if %arg2 -> (f32) {
          %3 = arith.select %arg3, %arg5, %arg4 : f32
          scf.yield %3 : f32
        } else {
          %3 = arith.select %arg3, %arg4, %arg5 : f32
          scf.yield %3 : f32
        }
        scf.yield %2 : f32
      } else {
        %2 = scf.if %arg2 -> (f32) {
          %3 = arith.select %arg3, %arg4, %arg5 : f32
          scf.yield %3 : f32
        } else {
          %3 = arith.select %arg3, %arg5, %arg4 : f32
          scf.yield %3 : f32
        }
        scf.yield %2 : f32
      }
      scf.yield %1 : f32
    }
    return %0 : f32
  }
}

// -----
module {
  func.func @also_deep_tree(%arg0: i1, %arg1: i1, %arg2: i1, %arg3: i1, %arg4: f32, %arg5: f32) -> f32 {
    %0 = scf.if %arg0 -> (f32) {
      %1 = scf.if %arg1 -> (f32) {
        %2 = scf.if %arg2 -> (f32) {
          %3 = arith.select %arg3, %arg4, %arg5 : f32
          scf.yield %3 : f32
        } else {
          %3 = arith.select %arg3, %arg5, %arg4 : f32
          scf.yield %3 : f32
        }
        scf.yield %2 : f32
      } else {
        %2 = scf.if %arg2 -> (f32) {
          %3 = arith.select %arg3, %arg5, %arg4 : f32
          scf.yield %3 : f32
        } else {
          %3 = arith.select %arg3, %arg4, %arg5 : f32
          scf.yield %3 : f32
        }
        scf.yield %2 : f32
      }
      scf.yield %1 : f32
    } else {
      %1 = scf.if %arg1 -> (f32) {
        %2 = scf.if %arg2 -> (f32) {
          %3 = arith.select %arg3, %arg5, %arg4 : f32
          scf.yield %3 : f32
        } else {
          %3 = arith.select %arg3, %arg4, %arg5 : f32
          scf.yield %3 : f32
        }
        scf.yield %2 : f32
      } else {
        %2 = scf.if %arg2 -> (f32) {
          %3 = arith.select %arg3, %arg4, %arg5 : f32
          scf.yield %3 : f32
        } else {
          %3 = arith.select %arg3, %arg5, %arg4 : f32
          scf.yield %3 : f32
        }
        scf.yield %2 : f32
      }
      scf.yield %1 : f32
    }
    return %0 : f32
  }
}

// -----
module {
  func.func @reverse_deep_tree(%arg0: i1, %arg1: i1, %arg2: i1, %arg3: i1, %arg4: f32, %arg5: f32) -> f32 {
    %0 = scf.if %arg0 -> (f32) {
      %1 = scf.if %arg1 -> (f32) {
        %2 = scf.if %arg2 -> (f32) {
          %3 = arith.select %arg3, %arg5, %arg4 : f32
          scf.yield %3 : f32
        } else {
          %3 = arith.select %arg3, %arg4, %arg5 : f32
          scf.yield %3 : f32
        }
        scf.yield %2 : f32
      } else {
        %2 = scf.if %arg2 -> (f32) {
          %3 = arith.select %arg3, %arg4, %arg5 : f32
          scf.yield %3 : f32
        } else {
          %3 = arith.select %arg3, %arg5, %arg4 : f32
          scf.yield %3 : f32
        }
        scf.yield %2 : f32
      }
      scf.yield %1 : f32
    } else {
      %1 = scf.if %arg1 -> (f32) {
        %2 = scf.if %arg2 -> (f32) {
          %3 = arith.select %arg3, %arg4, %arg5 : f32
          scf.yield %3 : f32
        } else {
          %3 = arith.select %arg3, %arg5, %arg4 : f32
          scf.yield %3 : f32
        }
        scf.yield %2 : f32
      } else {
        %2 = scf.if %arg2 -> (f32) {
          %3 = arith.select %arg3, %arg5, %arg4 : f32
          scf.yield %3 : f32
        } else {
          %3 = arith.select %arg3, %arg4, %arg5 : f32
          scf.yield %3 : f32
        }
        scf.yield %2 : f32
      }
      scf.yield %1 : f32
    }
    return %0 : f32
  }
}

// -----
// the same
