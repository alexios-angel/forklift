//! The `forklift` command.

use std::process::ExitCode;

mod expected;
mod opt;
mod options;

const USAGE: &str = "usage: forklift opt [options] <file>";

fn main() -> ExitCode {
    let mut args = std::env::args().skip(1);
    let result = match args.next().as_deref() {
        Some("opt") => opt::run(args),
        Some(other) => Err(format!("forklift: there is no command '{other}'\n{USAGE}")),
        None => Err(USAGE.to_owned()),
    };
    match result {
        Ok(true) => ExitCode::SUCCESS,
        Ok(false) => ExitCode::FAILURE,
        Err(message) => {
            eprintln!("{message}");
            ExitCode::FAILURE
        }
    }
}
