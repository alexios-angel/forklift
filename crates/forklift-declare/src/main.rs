//! `forklift-declare`: writes the declarations of MLIR's dialects. It is a tool for developers; a
//! build of Forklift doesn't need it, because what it writes is committed.

mod condition;
mod import;
mod records;

use std::process::ExitCode;

const USAGE: &str = "usage: forklift-declare DIALECT RECORDS.json
Writes the declarations of a dialect to standard output. The records come from
`llvm-tblgen --dump-json` on the .td file of the dialect's operations.";

fn run(args: &[String]) -> Result<String, String> {
    let [dialect, path] = args else { return Err(USAGE.to_owned()) };
    let text = std::fs::read_to_string(path).map_err(|error| format!("{path}: {error}"))?;
    let records = records::Records::read(&text).map_err(|error| format!("{path}: {error}"))?;
    import::import(&records, dialect)
}

fn main() -> ExitCode {
    let args: Vec<_> = std::env::args().skip(1).collect();
    match run(&args) {
        Ok(text) => {
            print!("{text}");
            ExitCode::SUCCESS
        }
        Err(error) => {
            eprintln!("forklift-declare: {error}");
            ExitCode::FAILURE
        }
    }
}
