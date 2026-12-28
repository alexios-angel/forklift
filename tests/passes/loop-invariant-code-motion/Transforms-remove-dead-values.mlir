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
  func.func @replace_dead_operation_results_with_poison(%arg0: vector<1xindex>) -> vector<1xindex> {
    %true = arith.constant true
    %0 = scf.while (%arg1 = %arg0) : (vector<1xindex>) -> vector<1xindex> {
      scf.condition(%true) %arg1 : vector<1xindex>
    } do {
    ^bb0(%arg1: vector<1xindex>):
      scf.yield %arg1 : vector<1xindex>
    }
    %1 = scf.while (%arg1 = %0) : (vector<1xindex>) -> vector<1xindex> {
      %2:3 = "test.three"(%0) : (vector<1xindex>) -> (i1, i32, vector<1xindex>)
      scf.condition(%2#0) %2#2 : vector<1xindex>
    } do {
    ^bb0(%arg1: vector<1xindex>):
      scf.yield %arg1 : vector<1xindex>
    }
    return %1 : vector<1xindex>
  }
}

