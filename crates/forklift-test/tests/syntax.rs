//! Each syntax that is written by hand is read, and printed as it was.

use forklift_ir::Context;
use forklift_ir::text::{PrintOptions, parse, print_op};
use forklift_ir::verify::verify;

fn round_trip(text: &str) -> String {
    let cx = Context::new(vec![forklift_test::dialect()]).with_unregistered(true);
    let source = cx.add_source("t", text);
    let module =
        parse(&cx, source, 0..text.len()).unwrap_or_else(|e| panic!("{}", e[0].render(&cx)));
    let root = module.op(module.root());
    verify(&cx, root).unwrap_or_else(|e| panic!("{}", e.render(&cx)));
    print_op(&cx, root, &PrintOptions::default())
}

#[test]
fn syntaxes_come_back() {
    let text = r#"module {
  %0 = "x.make"() : () -> index
  %1:2 = "x.make"() : () -> (i32, i32)
  test.isolated_region %0 {
    "x.use"(%0) : (index) -> ()
  }
  test.polyfor %arg0, %arg1 {
    "x.use"(%arg0, %arg1) : (index, index) -> ()
  }
  %2 = test.pretty_printed_region %1#1, %1#0 start test.special.op end : (i32, i32) -> i32
  %3 = test.region_if %1#0: i32 -> i32 then {
  ^bb0(%arg0: i32):
    test.region_if_yield %arg0 : i32
  } else {
  ^bb0(%arg0: i32):
    test.region_if_yield %arg0 : i32
  } join {
  ^bb0(%arg0: i32):
    test.region_if_yield %arg0 : i32
  }
  %4 = test.wrapping_region wraps "x.make"() : () -> i32
}
"#;
    assert_eq!(round_trip(text), text);
}

#[test]
fn parts_of_formats_come_back() {
    let text = r#"module {
  test.custom_dimension_list_attr dimension_list = 2x?x4
  test.custom_dimension_list_attr dimension_list = []
  test.with_nice_properties "a b" is -3
  test.with_nice_properties word is 7
  test.using_property_in_custom [1, 4, 20]
  test.using_property_ref_in_custom 1 + 4 = 5
  test.with_versioned_properties 1 | 2
  test.default_dialect {
    with_versioned_properties 1 | 2
    "test.terminator"() : () -> ()
  }
}
"#;
    assert_eq!(round_trip(text), text);
}
