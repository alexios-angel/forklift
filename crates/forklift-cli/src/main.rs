//! The `forklift` command.

use std::process::ExitCode;

mod expected;
mod filecheck;
mod lit;
mod opt;
mod options;
mod split_file;

const USAGE: &str = "\
usage: forklift opt [options] <file>
       forklift filecheck [options] <check-file>
       forklift lit [options] <path>...
       forklift not <command>
       forklift split-file [options] <file> <folder>";

fn main() -> ExitCode {
    let mut args = std::env::args().skip(1);
    let result = match args.next().as_deref() {
        Some("opt") => opt::run(args).map(|good| if good { 0 } else { 1 }),
        Some("filecheck") => filecheck::run(args),
        Some("lit") => lit::run(args),
        Some("not") => not(args),
        Some("split-file") => split_file::run(args),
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

/// Runs a command and turns its exit code around: it is good if the command fails. A command that
/// crashes is bad, but good after `--crash`.
fn not(args: impl Iterator<Item = String>) -> Result<u8, String> {
    let mut args = args.peekable();
    let crash = args.next_if(|word| word == "--crash").is_some();
    let program = args.next().ok_or(USAGE)?;
    let status = std::process::Command::new(&program).args(args).status();
    let status = status.map_err(|error| format!("not: {program}: {error}"))?;
    let good = match status.code() {
        Some(code) => code != 0 && !crash,
        None => crash,
    };
    Ok(u8::from(!good))
}
