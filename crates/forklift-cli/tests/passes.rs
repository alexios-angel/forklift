//! Compares passes with what the real mlir-opt makes of the same functions. The script
//! `tests/record/passes.py` records it: `tests/passes` has a folder with the functions, and one with
//! the results of each pass, which has the name of the pass. A function that a pass didn't change has
//! a mark there instead.

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use std::process::Command;

const MARK: &str = "// -----\n";
const SAME: &str = "// the same\n";

/// Functions that come out differently, because MLIR changes what they do. Each has the pass and the
/// file.
const DIFFERENT: [(&str, &str, &str); 3] = [
    // `x - 0` isn't `x` when it is rounded downward: for x = 0 it is -0.
    ("canonicalize", "Dialect-Arith-canonicalize.mlir", "test_subf_rounding_mode"),
    // The end is the start plus 4294967280, and the loop counts without a sign. So it runs often.
    // MLIR takes the number for -16 and drops the loop.
    (
        "canonicalize",
        "Dialect-SCF-trip_count.mlir",
        "trip_count_arith_add_negative_nuw_loop_unsigned",
    ),
    (
        "canonicalize",
        "Dialect-SCF-trip_count.mlir",
        "trip_count_arith_add_negative_nuw_loop_unsigned_step_dyn",
    ),
];

fn files(folder: &Path) -> Vec<PathBuf> {
    std::fs::read_dir(folder).unwrap().map(|entry| entry.unwrap().path()).collect()
}

/// The name of the first function with a body.
fn name(module: &str) -> String {
    let line = module.lines().find(|line| line.contains("func.func @")).unwrap_or(module);
    line.split(['@', '(']).nth(1).unwrap_or(line).to_owned()
}

/// Runs a pass over the functions of a file, and gives the names of those that come out differently.
/// The tool also checks each module after the pass.
fn different(pass: &str, input: &Path, expected: &str) -> Vec<String> {
    let output = Command::new(env!("CARGO_BIN_EXE_forklift"))
        .args(["opt", "--split-input-file", "--allow-unregistered-dialect"])
        .args([format!("--{pass}").as_ref(), input.as_os_str()])
        .output()
        .unwrap();
    let printed = String::from_utf8(output.stdout).unwrap();
    let said = String::from_utf8_lossy(&output.stderr);
    let given = std::fs::read_to_string(input).unwrap();
    let [given, printed, expected] =
        [&given, &printed, expected].map(|text| text.split(MARK).collect::<Vec<_>>());
    assert_eq!([printed.len(), expected.len()], [given.len(); 2], "{}: {said}", input.display());
    let wanted = given.iter().zip(expected).map(|(&old, new)| if new == SAME { old } else { new });
    let pairs = printed.into_iter().zip(wanted);
    pairs.filter(|(one, other)| one != other).map(|(_, other)| name(other)).collect()
}

#[test]
fn passes_give_what_they_give_in_mlir() {
    let folder = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tests/passes");
    let mut found = BTreeSet::new();
    let mut count = 0;
    for results in files(&folder) {
        let pass = results.file_name().unwrap().to_str().unwrap();
        if pass == "input" {
            continue;
        }
        for file in files(&results) {
            let name = file.file_name().unwrap().to_str().unwrap();
            let expected = std::fs::read_to_string(&file).unwrap();
            count += expected.split(MARK).count();
            let functions = different(pass, &folder.join("input").join(name), &expected);
            found.extend(functions.into_iter().map(|each| format!("{pass} {name} {each}")));
        }
    }
    assert!(count > 9000, "only {count} functions");
    let known = DIFFERENT.map(|(pass, file, function)| format!("{pass} {file} {function}"));
    assert_eq!(found, known.into());
}
