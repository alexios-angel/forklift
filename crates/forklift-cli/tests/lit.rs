//! Runs `forklift lit` over small test files whose endings are known.
#![cfg(unix)] // It refuses to run on Windows: tests/options.rs.

use std::path::{Path, PathBuf};
use std::process::Command;

const FILES: [(&str, &str); 16] = [
    ("lit.toml", "suffixes = ['.t']\nexclude = ['Inputs']\nfeatures = ['yes']\nskip = 'skip.txt'"),
    ("skip.txt", "skipped.t: it isn't for us\n"),
    ("skipped.t", "RUN: false-program"),
    ("Inputs/no.t", "RUN: false-program"),
    ("other.txt", "RUN: false-program"),
    (
        "pass.t",
        "RUN: echo a b > %t && cat %t | tr a c 2> %t.e | cmp %t.2 - ; echo x\nRUN: cmp %t.e %t.e",
    ),
    ("fail.t", "RUN: echo told\nRUN: test a = b\nRUN: echo never"),
    ("expected.t", "XFAIL: yes\nRUN: test a = b"),
    ("surprise.t", "XFAIL: *\nRUN: true"),
    ("not-expected.t", "XFAIL: no\nRUN: true"),
    ("requires.t", "REQUIRES: no\nRUN: false-program"),
    ("unsupported.t", "UNSUPPORTED: yes && !no\nRUN: false-program"),
    ("wrong.t", "RUN: false-program"),
    ("sub/slow.t", "RUN: cat %S/../lit.toml | sed -n -e ':a' -e 'ba'"),
    ("sub/word.t", "RUN: test %word = WORD=here"),
    ("sub/lit.toml", "[substitutions]\n'%word' = 'WORD=here'"),
];

struct Folder(PathBuf);

impl Folder {
    fn new(name: &str) -> Self {
        let name = format!("forklift-lit-{name}-{}", std::process::id());
        let folder = std::env::temp_dir().join(name);
        for (name, text) in FILES {
            let path = folder.join(name);
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(path, text).unwrap();
        }
        Self(folder)
    }
}

impl Drop for Folder {
    fn drop(&mut self) {
        // It is in the system's folder for temporary files, so leaving it does no harm.
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn lit(folder: &Path, options: &[&str]) -> (Option<i32>, Vec<String>) {
    let output = Command::new(env!("CARGO_BIN_EXE_forklift"))
        .args(["lit", "--timeout=1"])
        .args(options)
        .current_dir(folder)
        .output()
        .unwrap();
    assert!(output.stderr.is_empty(), "{}", String::from_utf8_lossy(&output.stderr));
    let text = String::from_utf8(output.stdout).unwrap();
    (output.status.code(), text.lines().map(str::to_owned).collect())
}

#[test]
fn endings() {
    let folder = Folder::new("endings");
    let (code, mut lines) = lit(&folder.0, &["-a", "-j=2", "."]);
    let counts = lines.pop().unwrap();
    lines.sort();
    let expected = [
        "FAIL: fail.t",
        "FAIL: sub/slow.t",
        "PASS: not-expected.t",
        "PASS: sub/word.t",
        "SKIPPED: skipped.t",
        "UNRESOLVED: wrong.t",
        "UNSUPPORTED: requires.t",
        "UNSUPPORTED: unsupported.t",
        "XFAIL: expected.t",
        "XPASS: surprise.t",
    ];
    // `pass.t` compares with a file that isn't there, and `;` goes on after that.
    let expected: Vec<_> = expected.into_iter().chain(["PASS: pass.t"]).collect();
    let mut expected: Vec<_> = expected.into_iter().map(str::to_owned).collect();
    expected.sort();
    assert_eq!(lines, expected);
    assert_eq!(counts, "3 PASS, 1 XFAIL, 2 UNSUPPORTED, 1 SKIPPED, 2 FAIL, 1 XPASS, 1 UNRESOLVED");
    assert_eq!(code, Some(1));

    let (code, lines) = lit(&folder.0, &["-v", "fail.t"]);
    let shown = ["FAIL: fail.t", "# RUN: at line 1", "$ echo told", "told", "# RUN: at line 2"];
    assert_eq!(lines[..5], shown);
    assert_eq!(lines[5..], ["$ test a = b", "# failed: exit code 1", "1 FAIL"]);
    assert_eq!(code, Some(1));
}

#[test]
fn keeps_only_the_working_folder_that_was_asked_for() {
    let folder = Folder::new("work");
    std::fs::write(folder.0.join("where.t"), "RUN: echo %t > %S/path").unwrap();
    let work = |options: &[&str]| {
        assert_eq!(lit(&folder.0, &[options, &["where.t"]].concat()).0, Some(0));
        let path = std::fs::read_to_string(folder.0.join("path")).unwrap();
        PathBuf::from(path.trim()).parent().unwrap().to_owned()
    };
    assert!(!work(&[]).exists());
    assert!(work(&["--work", "kept"]).exists());
}

#[test]
fn known_failures() {
    let folder = Folder::new("known");
    let list = folder.0.join("failing.txt");
    std::fs::write(&list, "fail.t\nwrong.t\n").unwrap();
    let failing = ["--failing", "failing.txt"];
    assert_eq!(lit(&folder.0, &[&failing[..], &["fail.t", "pass.t"]].concat()).0, Some(0));
    assert_eq!(lit(&folder.0, &[&failing[..], &["fail.t", "surprise.t"]].concat()).0, Some(1));
    std::fs::write(&list, "pass.t\n").unwrap();
    let (code, lines) = lit(&folder.0, &[&failing[..], &["pass.t"]].concat());
    assert_eq!((code, lines.last().map(String::as_str)), (Some(1), Some("pass.t")));
}

#[test]
fn table() {
    let folder = Folder::new("table");
    let (code, lines) = lit(&folder.0, &["--table", "pass.t", "sub"]);
    let numbers: Vec<Vec<_>> =
        lines[1..].iter().map(|line| line.split_whitespace().collect()).collect();
    assert_eq!(
        numbers,
        [["pass.t", "1", "0", "0"], ["sub", "1", "1", "0"], ["total", "2", "1", "0"]]
    );
    assert_eq!(code, Some(1));
}
