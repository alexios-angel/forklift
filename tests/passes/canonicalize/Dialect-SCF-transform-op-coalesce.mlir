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
  func.func @trip_one_loops(%arg0: tensor<?x?xf32>, %arg1: index, %arg2: index) -> tensor<?x?xf32> {
    %c0 = arith.constant 0 : index
    %c1 = arith.constant 1 : index
    %0 = scf.for %arg3 = %c0 to %arg1 step %c1 iter_args(%arg4 = %arg0) -> (tensor<?x?xf32>) {
      %1 = scf.for %arg5 = %c0 to %arg2 step %c1 iter_args(%arg6 = %arg4) -> (tensor<?x?xf32>) {
        %2 = "some_use"(%arg6, %c0, %c0, %arg3, %c0, %arg5) : (tensor<?x?xf32>, index, index, index, index, index) -> tensor<?x?xf32>
        scf.yield %2 : tensor<?x?xf32>
      }
      scf.yield %1 : tensor<?x?xf32>
    }
    return %0 : tensor<?x?xf32>
  }
}

// -----
module {
  func.func @all_outer_trip_one(%arg0: tensor<?x?xf32>, %arg1: index) -> tensor<?x?xf32> {
    %c0 = arith.constant 0 : index
    %c1 = arith.constant 1 : index
    %0 = scf.for %arg2 = %c0 to %arg1 step %c1 iter_args(%arg3 = %arg0) -> (tensor<?x?xf32>) {
      %1 = "some_use"(%arg3, %c0, %c0, %arg2) : (tensor<?x?xf32>, index, index, index) -> tensor<?x?xf32>
      scf.yield %1 : tensor<?x?xf32>
    }
    return %0 : tensor<?x?xf32>
  }
}

// -----
// the same
