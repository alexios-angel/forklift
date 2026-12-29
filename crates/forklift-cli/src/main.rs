//! The `forklift` command.

use std::process::ExitCode;

use clap::Parser;

mod expected;
mod filecheck;
mod lit;
mod opt;
mod options;
mod passes;
mod split_file;

/// MLIR's tools in Rust
#[derive(Parser)]
#[command(name = "forklift", version)]
enum Tool {
    /// MLIR modular optimizer driver: read modules, check them and print them, as `mlir-opt` does
    Opt(opt::Config),
    /// Compare a text with the patterns in a file, as `FileCheck` does
    Filecheck(filecheck::Config),
    /// Run the commands in test files, as LLVM's `lit` does
    Lit(lit::Config),
    /// Run a command, and succeed if it fails
    Not {
        /// The command has to crash
        #[arg(long)]
        crash: bool,
        #[arg(required = true, trailing_var_arg = true, allow_hyphen_values = true)]
        command: Vec<String>,
    },
    /// Write the parts of a file to files of their own, as `split-file` does
    SplitFile(split_file::Config),
}

/// Stack for what is nested as deep as a file may have it. Windows would give a program 1 MB.
const STACK: usize = 8 << 20;

fn main() -> ExitCode {
    match std::thread::Builder::new().stack_size(STACK).spawn(run).map(|thread| thread.join()) {
        Ok(Ok(code)) => code,
        // The panic has told what is wrong.
        Ok(Err(_)) => ExitCode::from(101),
        Err(error) => {
            eprintln!("forklift: {error}");
            ExitCode::FAILURE
        }
    }
}

fn run() -> ExitCode {
    let mut args: Vec<_> = options::words().collect();
    if args.get(1).is_some_and(|name| name == "filecheck") {
        args.splice(2..2, filecheck::usual_options());
    }
    let result = options::read(args).and_then(|tool| match tool {
        Tool::Opt(config) => opt::run(&config).map(|good| if good { 0 } else { 1 }),
        Tool::Filecheck(config) => Ok(filecheck::run(&config)),
        Tool::Lit(config) => lit::run(&config),
        Tool::Not { crash, command } => not(crash, &command),
        Tool::SplitFile(config) => split_file::run(&config),
    });
    match result {
        Ok(code) => ExitCode::from(code),
        Err(message) => {
            eprintln!("{message}");
            ExitCode::FAILURE
        }
    }
}

/// Runs a command and turns its exit code around: it is good if the command fails. A command that
/// crashes is bad, but good if it has to crash.
fn not(crash: bool, command: &[String]) -> Result<u8, String> {
    let [program, args @ ..] = command else { return Err("not: no command".to_owned()) };
    let status = std::process::Command::new(program).args(args).status();
    let status = status.map_err(|error| format!("not: {program}: {error}"))?;
    let good = match status.code() {
        Some(code @ 0..) => code != 0 && !crash,
        // Windows tells of a crash with a negative number, other systems with no number.
        _ => crash,
    };
    Ok(u8::from(!good))
}
