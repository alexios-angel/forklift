"builtin.module"() ({
  "func.func"() <{function_type = () -> (), sym_name = "correct_number_of_regions"}> ({
    "test.two_region_op"() ({
      "work"() : () -> ()
    }, {
      "work"() : () -> ()
    }) : () -> ()
    "func.return"() : () -> ()
  }) : () -> ()
}) : () -> ()

// -----
"builtin.module"() ({
  "func.func"() <{function_type = () -> (), sym_name = "missing_regions"}> ({
    "test.two_region_op"() ({
      "work"() : () -> ()
    }) : () -> ()
    "func.return"() : () -> ()
  }) : () -> ()
}) : () -> ()

// -----
"builtin.module"() ({
  "func.func"() <{function_type = () -> (), sym_name = "extra_regions"}> ({
    "test.two_region_op"() ({
      "work"() : () -> ()
    }, {
      "work"() : () -> ()
    }, {
      "work"() : () -> ()
    }) : () -> ()
    "func.return"() : () -> ()
  }) : () -> ()
}) : () -> ()

// -----
"builtin.module"() ({
  "func.func"() <{function_type = () -> (), sym_name = "unnamed_region_has_wrong_number_of_blocks"}> ({
    "test.sized_region_op"() ({
      "work"() : () -> ()
      "cf.br"()[^bb1] : () -> ()
    ^bb1:  // pred: ^bb0
      "work"() : () -> ()
    }, {
      "work"() : () -> ()
      "cf.br"()[^bb1] : () -> ()
    ^bb1:  // pred: ^bb0
      "work"() : () -> ()
    }) : () -> ()
    "func.return"() : () -> ()
  }) : () -> ()
}) : () -> ()

// -----
"builtin.module"() ({
  "func.func"() <{function_type = () -> (), sym_name = "named_region_has_wrong_number_of_blocks"}> ({
    "test.sized_region_op"() ({
      "work"() : () -> ()
    }, {
      "work"() : () -> ()
    }) : () -> ()
    "func.return"() : () -> ()
  }) : () -> ()
}) : () -> ()

// -----
"builtin.module"() ({
  "test.unregistered_without_terminator"() ({
  ^bb0:
  }) : () -> ()
}) : () -> ()

