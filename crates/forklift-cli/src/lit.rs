//! `forklift lit`: runs test files as LLVM's `lit` does.

use std::collections::{BTreeMap, BTreeSet};
use std::io::Write as _;
use std::path::{Path, PathBuf};
use std::time::Duration;

use clap::Args;
use forklift_lit::{Ending, Report, Tools};

use crate::options::TOOLS;

const TOOL: &str = "forklift lit";

/// The options of the tool.
#[derive(Args)]
pub struct Config {
    /// Tests, or folders with tests
    #[arg(required = true, value_name = "PATH")]
    paths: Vec<PathBuf>,
    /// Show all tests, not only those that fail
    #[arg(short = 'a')]
    show_all: bool,
    /// Show what the commands of a failed test printed
    #[arg(short = 'v')]
    show_logs: bool,
    /// Run this many tests at a time [default: one for each processor]
    #[arg(short = 'j', value_name = "N")]
    threads: Option<usize>,
    /// Stop a test after this many seconds
    #[arg(long, value_name = "N", default_value_t = 60)]
    timeout: u64,
    /// Keep the temporary files in this folder
    #[arg(long, value_name = "FOLDER")]
    work: Option<PathBuf>,
    /// What to run for a tool that tests call
    #[arg(long = "tool", value_name = "NAME=COMMAND", value_parser = tool)]
    tools: Vec<(String, Vec<String>)>,
    /// A file with the names of tests that are known to fail
    #[arg(long, value_name = "FILE")]
    failing: Option<PathBuf>,
    /// Only count, for each path
    #[arg(long)]
    table: bool,
}

/// Reads an option such as `--tool mlir-opt=forklift opt`.
fn tool(text: &str) -> Result<(String, Vec<String>), &'static str> {
    let (name, command) = text.split_once('=').ok_or("there is no `=`")?;
    Ok((name.to_owned(), command.split_whitespace().map(str::to_owned).collect()))
}

/// Runs the tool. The result is its exit code.
pub fn run(config: &Config) -> Result<u8, String> {
    // The commands in tests are lines for a Unix shell, where `\` in a path is something else.
    if cfg!(windows) {
        return Err(format!("{TOOL}: tests can't be run on Windows yet"));
    }
    let failed = |path: &Path, error| format!("{TOOL}: {}: {error}", path.display());
    let known = match &config.failing {
        Some(path) => std::fs::read_to_string(path).map_err(|error| failed(path, error))?,
        None => String::new(),
    };
    let known: BTreeSet<&str> = known.lines().collect();
    let own = std::env::temp_dir().join(format!("forklift-lit-{}", std::process::id()));
    let work = config.work.as_ref().unwrap_or(&own);
    let work = std::path::absolute(work).map_err(|error| failed(work, error))?;
    let seen = |report: &Report| {
        let bad = report.ending.is_bad() && !config.table && !known.contains(&*report.name);
        if !bad && !config.show_all {
            return;
        }
        let mut text = format!("{}: {}\n", report.ending.name(), report.name);
        if bad && config.show_logs {
            text += &report.log;
        }
        // Nothing can be told if stdout is closed.
        let _ = std::io::stdout().write_all(text.as_bytes());
    };
    let threads =
        config.threads.or_else(|| std::thread::available_parallelism().ok().map(usize::from));
    let threads = threads.unwrap_or(1);
    let reports = forklift_lit::run(&config.paths, &config.tools()?, &work, threads, seen);
    if config.work.is_none() && work.exists() {
        std::fs::remove_dir_all(&work).map_err(|error| failed(&work, error))?;
    }
    let reports = reports?;
    if config.table {
        print!("{}", table(&config.paths, &reports));
        return Ok(u8::from(reports.iter().any(|report| report.ending.is_bad())));
    }
    Ok(u8::from(!summary(&reports, &known)))
}

impl Config {
    fn tools(&self) -> Result<Tools, String> {
        let program = std::env::current_exe().map_err(|error| format!("{TOOL}: {error}"))?;
        let own = |command: &str| vec![program.display().to_string(), command.to_owned()];
        let ours = TOOLS.map(|(name, command)| (name.to_owned(), own(command)));
        let commands = ours.into_iter().chain(self.tools.iter().cloned()).collect();
        Ok(Tools { commands, timeout: Duration::from_secs(self.timeout) })
    }
}

/// Tells how many tests ended in which way, and whether all is as expected.
fn summary(reports: &[Report], known: &BTreeSet<&str>) -> bool {
    let is_known = |report: &&Report| known.contains(&*report.name);
    let mut counts: BTreeMap<Ending, usize> = BTreeMap::new();
    reports.iter().for_each(|report| *counts.entry(report.ending).or_default() += 1);
    let words: Vec<_> =
        counts.iter().map(|(ending, count)| format!("{count} {}", ending.name())).collect();
    println!("{}", words.join(", "));
    let (bad, good): (Vec<_>, Vec<_>) = reports.iter().partition(|report| report.ending.is_bad());
    let mended: Vec<_> = good.into_iter().filter(is_known).map(|report| &*report.name).collect();
    if !mended.is_empty() {
        println!("listed as failing, but they don't fail:\n{}", mended.join("\n"));
    }
    mended.is_empty() && bad.iter().all(is_known)
}

/// How many tests passed, failed and weren't run for each path.
fn table(paths: &[PathBuf], reports: &[Report]) -> String {
    let count = |group: Option<usize>, column: fn(Ending) -> bool| {
        let inside = |report: &&Report| group.is_none_or(|group| group == report.group);
        reports.iter().filter(inside).filter(|report| column(report.ending)).count()
    };
    let row = |name: String, group| {
        let passed = count(group, |ending| matches!(ending, Ending::Pass | Ending::ExpectedFail));
        let failed = count(group, Ending::is_bad);
        let rest = count(group, |ending| matches!(ending, Ending::Skipped | Ending::Unsupported));
        format!("{name:<36}{passed:>8}{failed:>8}{rest:>13}\n")
    };
    let mut text = format!("{:<36}{:>8}{:>8}{:>13}\n", "", "passed", "failed", "not covered");
    for (group, path) in paths.iter().enumerate() {
        text += &row(path.display().to_string(), Some(group));
    }
    text + &row("total".to_owned(), None)
}
