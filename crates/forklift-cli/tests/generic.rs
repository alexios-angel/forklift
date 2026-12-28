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

#[test]
fn says_what_mlir_says() {
    let folder = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tests/messages");
    for name in ["edges", "types"] {
        let output = Command::new(env!("CARGO_BIN_EXE_forklift"))
            .args(["opt", "--split-input-file", "--allow-unregistered-dialect"])
            .args(["--mlir-print-op-generic", &format!("{name}.mlir")])
            .current_dir(&folder)
            .output()
            .unwrap();
        let recorded =
            |end| std::fs::read_to_string(folder.join(name).with_extension(end)).unwrap();
        assert_eq!(String::from_utf8_lossy(&output.stderr), recorded("errors"));
        assert_eq!(String::from_utf8_lossy(&output.stdout), recorded("printed"));
    }
}
