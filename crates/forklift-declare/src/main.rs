//! `forklift-declare`: writes the declarations of MLIR's dialects, and the Rust and Python code that
//! comes from declarations. It is a tool for developers; a build of Forklift doesn't need it, because
//! what it writes is committed.

mod condition;
mod generate;
mod import;
mod python;
mod records;

use std::path::{Path, PathBuf};
use std::process::ExitCode;

use clap::{Parser, Subcommand};

/// Writes the declarations of a dialect, or the code that comes from them, to standard output.
#[derive(Parser)]
struct Options {
    #[command(subcommand)]
    task: Task,
}

#[derive(Subcommand)]
enum Task {
    /// Writes the declarations of one of MLIR's dialects.
    Import {
        /// The name of the dialect.
        dialect: String,
        /// What `llvm-tblgen --dump-json` writes for the .td file of the dialect's operations.
        records: PathBuf,
    },
    /// Writes an enum of a dialect's operations, with a type for each that gives its parts by name.
    Rust {
        /// The declarations of the dialect.
        declarations: PathBuf,
    },
    /// Writes a module of `forklift.dialects`, with a class for each operation that it has none for.
    Python {
        /// The declarations of the dialect.
        declarations: PathBuf,
        /// The module as it is. Two lines in it say where the classes go.
        module: PathBuf,
    },
}

fn read(path: &Path) -> Result<String, String> {
    std::fs::read_to_string(path).map_err(|error| format!("{}: {error}", path.display()))
}

fn run(task: Task) -> Result<String, String> {
    match task {
        Task::Import { dialect, records } => {
            let found = records::Records::read(&read(&records)?);
            let found = found.map_err(|error| format!("{}: {error}", records.display()))?;
            import::import(&found, &dialect)
        }
        Task::Rust { declarations } => generate::generate(&read(&declarations)?)
            .map_err(|error| format!("{}: {error}", declarations.display())),
        Task::Python { declarations, module } => {
            python::generate(&read(&declarations)?, &read(&module)?)
                .map_err(|error| format!("{}: {error}", module.display()))
        }
    }
}

fn main() -> ExitCode {
    match run(Options::parse().task) {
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
