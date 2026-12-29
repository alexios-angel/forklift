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
fn a_right_module_survives_the_roundtrip() {
    let text =
        "func.func @f(%a: i32) -> i32 {\n  %b = arith.addi %a, %a : i32\n  return %b : i32\n}\n";
    let (code, printed, message) = forklift(&["opt", "--verify-roundtrip", "-"], text);
    assert_eq!((code, message.as_str()), (Some(0), ""));
    assert!(printed.contains("arith.addi %arg0, %arg0 : i32"));
}

const TWICE: &str = "func.func @f(%a: i32) -> i32 {
  %0 = arith.addi %a, %a : i32
  %1 = arith.addi %a, %a : i32
  %2 = arith.subi %0, %1 : i32
  return %2 : i32
}
";

/// The difference is 0 only once it is known that both sums are the same.
#[test]
fn passes_run_in_the_order_of_the_command_line() {
    let run = |args: &[&str]| {
        let all: Vec<_> = std::iter::once("opt").chain(args.iter().copied()).collect();
        let (code, printed, message) = forklift(&all, TWICE);
        assert_eq!((code, message.as_str()), (Some(0), ""), "{args:?}");
        printed.contains("arith.subi")
    };
    assert!(run(&["--canonicalize", "--cse"]));
    assert!(!run(&["--cse", "--canonicalize"]));
    assert!(!run(&["--cse", "--canonicalize=top-down=false max-iterations=3"]));
    assert!(!run(&["--pass-pipeline=builtin.module(func.func(cse,canonicalize))"]));
    assert!(run(&["--pass-pipeline=builtin.module(func.func(canonicalize),cse)"]));
    // Nothing to do is not the same as nothing said.
    assert!(run(&["--pass-pipeline=builtin.module()"]));
}

#[test]
fn mistakes_in_a_pipeline_are_explained() {
    let error = |args: &[&str]| {
        let all: Vec<_> = std::iter::once("opt").chain(args.iter().copied()).collect();
        let (code, printed, message) = forklift(&all, TWICE);
        assert_eq!((code, printed.as_str()), (Some(1), ""), "{args:?}");
        message
    };
    let both = error(&["--cse", "--pass-pipeline=builtin.module(cse)"]);
    assert!(both.contains("'-pass-pipeline' option can't be used with individual pass options"));
    let unknown = error(&["--pass-pipeline=builtin.module(cse,nothing)"]);
    let wanted = "Parser:1:5: error: 'nothing' does not refer to a registered pass or pass \
                  pipeline\ncse,nothing\n    ^";
    assert!(unknown.contains(wanted), "{unknown}");
    let option = error(&["--canonicalize=nothing=1"]);
    assert!(option.contains("no such option nothing"), "{option}");
    let other = error(&["--pass-pipeline=func.func(cse)"]);
    assert!(other.contains("can't run 'func.func' pass manager on 'builtin.module' op"));
}

#[test]
fn a_pipeline_can_be_shown() {
    let (_, _, message) = forklift(&["opt", "--cse", "--dump-pass-pipeline"], TWICE);
    assert_eq!(message, "Pass Manager with 1 passes:\nbuiltin.module(\n  cse\n)\n");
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
    // 0xC0000005 is what Windows gives for a program that read where it may not.
    let crash = if cfg!(windows) {
        ["cmd", "/c", "exit -1073741819"]
    } else {
        ["sh", "-c", "kill -SEGV $$"]
    };
    assert_eq!(not(&[&["--crash"], &crash[..]].concat()), Some(0));
    assert_eq!(not(&crash), Some(1));
}

#[cfg(windows)]
#[test]
fn lit_is_refused_on_windows() {
    let run = Command::new(env!("CARGO_BIN_EXE_forklift")).args(["lit", "."]).output().unwrap();
    assert!(!run.status.success());
    let said = String::from_utf8(run.stderr).unwrap();
    assert!(said.contains("tests can't be run on Windows yet"), "{said}");
}
