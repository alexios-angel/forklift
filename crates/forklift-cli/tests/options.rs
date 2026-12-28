//! What options do that no other test uses.

use std::io::Write as _;
use std::path::Path;
use std::process::{Command, Stdio};

/// Runs `forklift` with a text to read. Gives its exit code and what it prints and says.
fn forklift(args: &[&str], input: &str) -> (Option<i32>, String, String) {
    let mut child = Command::new(env!("CARGO_BIN_EXE_forklift"))
        .args(args)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    // A command that refuses its options doesn't read this.
    let _ = child.stdin.take().unwrap().write_all(input.as_bytes());
    let output = child.wait_with_output().unwrap();
    let text = |bytes| String::from_utf8(bytes).unwrap();
    (output.status.code(), text(output.stdout), text(output.stderr))
}

/// How many parts `forklift opt` finds in a file. Each of them is one module, or is put into one.
fn parts(option: &str, input: &str) -> usize {
    let printed = forklift(&["opt", option, "-"], input).1;
    printed.lines().filter(|line| line.starts_with("module {")).count()
}

#[test]
fn splits_input_at_a_marker() {
    let file = "module {}\n// -----\nmodule {}\n// ----\nmodule {}\n// ----\nmodule {}\n";
    assert_eq!(parts("--split-input-file", file), 2);
    assert_eq!(parts("--split-input-file=", file), 2);
    assert_eq!(parts("--split-input-file=// ----", file), 3);
    assert_eq!(parts("--split-input-file=// nowhere", file), 1);
}

#[test]
fn a_line_that_is_almost_a_marker_is_pointed_at() {
    let file = "module {}\n// ---- -\nmodule {}\n";
    let (_, _, message) = forklift(&["opt", "--split-input-file", "-"], file);
    let wanted = "<stdin>:2:7: warning: near miss with file split marker\n// ---- -\n      ^\n";
    assert_eq!(message, wanted);
}

/// What isn't kept in the generic form is lost for good, so the check has to use that one.
#[test]
fn a_module_is_compared_in_the_generic_form() {
    let text =
        "func.func @f(%a: i32) -> i32 {\n  %b = arith.addi %a, %a : i32\n  return %b : i32\n}\n";
    let (code, printed, message) = forklift(&["opt", "--verify-roundtrip", "-"], text);
    assert_eq!((code, message.as_str()), (Some(0), ""));
    assert!(printed.contains("arith.addi %arg0, %arg0 : i32"));
}

#[test]
fn filecheck_wants_some_input() {
    let folder = Path::new(env!("CARGO_TARGET_TMPDIR"));
    let checks = folder.join("nothing.txt");
    std::fs::write(&checks, "CHECK-NOT: a\n").unwrap();
    let checks = checks.to_str().unwrap();
    let (code, _, message) = forklift(&["filecheck", checks], "");
    assert_eq!((code, message.contains("'<stdin>' is empty")), (Some(2), true), "{message}");
    assert_eq!(forklift(&["filecheck", "--allow-empty", checks], "").0, Some(0));
    assert_eq!(forklift(&["filecheck", checks], "b").0, Some(0));
}

#[test]
fn split_file_keeps_the_numbers_of_lines_if_asked() {
    let folder = Path::new(env!("CARGO_TARGET_TMPDIR")).join("split");
    let whole = Path::new(env!("CARGO_TARGET_TMPDIR")).join("whole.txt");
    std::fs::write(&whole, "//--- a\none\n//--- b\ntwo\n").unwrap();
    let paths = [whole.to_str().unwrap(), folder.to_str().unwrap()];
    let second = || std::fs::read_to_string(folder.join("b")).unwrap();
    assert_eq!(forklift(&["split-file", paths[0], paths[1]], "").0, Some(0));
    assert_eq!(second(), "two\n");
    assert_eq!(forklift(&["split-file", "-leading-lines", paths[0], paths[1]], "").0, Some(0));
    assert_eq!(second(), "\n\n\ntwo\n");
}

#[test]
fn not_turns_an_ending_around() {
    let not = |args: &[&str]| forklift(&[&["not"], args].concat(), "").0;
    assert_eq!(not(&["false"]), Some(0));
    assert_eq!(not(&["true", "--crash"]), Some(1));
    assert_eq!(not(&["--crash", "false"]), Some(1));
    assert_eq!(not(&["--crash", "sh", "-c", "kill -SEGV $$"]), Some(0));
    assert_eq!(not(&["sh", "-c", "kill -SEGV $$"]), Some(1));
}
