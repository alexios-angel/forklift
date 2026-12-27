//! The `forklift` command.

use std::process::ExitCode;

mod expected;
mod filecheck;
mod opt;
mod options;

const USAGE: &str =
    "usage: forklift opt [options] <file>\n       forklift filecheck [options] <check-file>";

fn main() -> ExitCode {
    let mut args = std::env::args().skip(1);
    let result = match args.next().as_deref() {
        Some("opt") => opt::run(args).map(|good| if good { 0 } else { 1 }),
        Some("filecheck") => filecheck::run(args),
        Some(other) => Err(format!("forklift: there is no command '{other}'\n{USAGE}")),
        None => Err(USAGE.to_owned()),
    };
    match result {
        Ok(code) => ExitCode::from(code),
        Err(message) => {
            eprintln!("{message}");
            ExitCode::FAILURE
        }
    }
}
