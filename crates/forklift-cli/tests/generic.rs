//! Compares `forklift opt` with what the real mlir-opt printed. The scripts in `tests/record` record
//! it: `generic.sh` for the modules in MLIR's own test files, `messages.sh` for texts with mistakes.

use std::collections::BTreeSet;
use std::path::Path;
use std::process::Command;

/// Files with something that isn't there yet.
const LATER: [&str; 5] = [
    // Resources at the end of a file.
    "Dialect-Arith-canonicalize.mlir",
    "Dialect-Builtin-Bytecode-builtin_fixed.mlir",
    "IR-dense-resource-elements-attr.mlir",
    "IR-pretty-resources-print.mlir",
    // A vector of LLVM's pointers.
    "IR-test-verifiers-type.mlir",
];

#[test]
fn prints_what_mlir_prints() {
    let folder = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tests/generic");
    let mut files = 0;
    let mut different = BTreeSet::new();
    for entry in std::fs::read_dir(folder).unwrap() {
        let path = entry.unwrap().path();
        let output = Command::new(env!("CARGO_BIN_EXE_forklift"))
            .args(["opt", "--split-input-file", "--allow-unregistered-dialect"])
            .args(["--mlir-print-op-generic", "--verify-roundtrip"])
            .arg(&path)
            .output()
            .unwrap();
        files += 1;
        if output.stdout != std::fs::read(&path).unwrap() {
            different.insert(path.file_name().unwrap().to_str().unwrap().to_owned());
        }
    }
    assert!(files > 200, "only {files} files");
    assert_eq!(different, LATER.map(str::to_owned).into());
}

/// Runs `forklift opt` in the folder of the recordings. Gives what it prints and what it says.
fn opt(folder: &Path, args: &[&str]) -> [String; 2] {
    let output = Command::new(env!("CARGO_BIN_EXE_forklift"))
        .args(["opt", "--split-input-file", "--allow-unregistered-dialect"])
        .args(args)
        .current_dir(folder)
        .output()
        .unwrap();
    [output.stdout, output.stderr].map(|text| String::from_utf8_lossy(&text).into_owned())
}

/// Each file in `tests/messages` stands beside what the real tool prints and says about it.
#[test]
fn says_what_mlir_says() {
    let folder = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tests/messages");
    let files = std::fs::read_dir(&folder).unwrap().map(|entry| entry.unwrap().path());
    let files: Vec<_> = files.filter(|file| file.extension().unwrap() == "mlir").collect();
    assert!(!files.is_empty());
    for file in files {
        let name = file.file_name().unwrap().to_str().unwrap();
        let read = |end| std::fs::read_to_string(file.with_extension(end)).unwrap();
        let [custom, errors] = opt(&folder, &[name]);
        assert_eq!(errors, read("errors"));
        assert_eq!(custom, read("custom"));
        assert_eq!(opt(&folder, &[name, "--mlir-print-op-generic"])[0], read("generic"));
    }
}

/// The README shows a text with a mistake, and twice what the real tool says about it.
#[test]
fn says_what_the_readme_shows() {
    let readme = include_str!("../../../README.md");
    let (_, puzzle) = readme.split_once("Spot the difference\n").unwrap();
    let mut blocks = puzzle.split("```").skip(1).step_by(2);
    let text = blocks.next().unwrap().strip_prefix("mlir\n").unwrap();
    let folder = Path::new(env!("CARGO_TARGET_TMPDIR"));
    std::fs::write(folder.join("bigger.mlir"), text).unwrap();
    let said = format!("text\n{}", opt(folder, &["bigger.mlir"])[1]);
    assert_eq!([blocks.next(), blocks.next()], [Some(&*said); 2]);
}

/// It also shows a function before and after two passes.
#[test]
fn simplifies_what_the_readme_shows() {
    let readme = include_str!("../../../README.md");
    let (_, passes) = readme.split_once("Let it tidy up\n").unwrap();
    let mut blocks =
        passes.split("```mlir\n").skip(1).map(|rest| rest.split("```").next().unwrap());
    let folder = Path::new(env!("CARGO_TARGET_TMPDIR"));
    std::fs::write(folder.join("price.mlir"), blocks.next().unwrap()).unwrap();
    let after = blocks.next().unwrap();
    let pipeline = "--pass-pipeline=builtin.module(func.func(cse,canonicalize{max-iterations=5}))";
    for passes in [&["--cse", "--canonicalize"][..], &[pipeline]] {
        let [printed, said] = opt(folder, &[passes, &["price.mlir"]].concat());
        assert_eq!((printed.trim_end(), &*said), (after.trim_end(), ""));
    }
}
