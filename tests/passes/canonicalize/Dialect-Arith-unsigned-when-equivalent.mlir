// the same
// -----
// the same
// -----
// the same
// -----
module {
  func.func private @external() -> i8
  func.func @no_integer_or_index(%arg0: vector<1xi32>) -> vector<1xi1> {
    %cst = arith.constant dense<0> : vector<1xi32>
    %0 = arith.cmpi sgt, %arg0, %cst : vector<1xi32>
    return %0 : vector<1xi1>
  }
}

