//! `forklift lit`: runs test files as LLVM's `lit` does.

use std::collections::{BTreeMap, BTreeSet};
use std::io::Write as _;
use std::path::PathBuf;
use std::time::Duration;

use forklift_lit::{Ending, Report, Tools};

use crate::options::{Given, Options};

const TOOL: &str = "forklift lit";
/// The tools of LLVM that tests call, and the commands of ours that stand for them.
const TOOLS: [(&str, &str); 3] =
    [("mlir-opt", "opt"), ("FileCheck", "filecheck"), ("split-file", "split-file")];

const USAGE: &str = "\
usage: forklift lit [options] <path>...
  -a                    show all tests, not only those that fail
  -v                    show what the commands of a failed test printed
  -j N                  run N tests at a time
  --timeout N           stop a test after N seconds
  --work FOLDER         keep the temporary files in this folder
  --tool NAME=COMMAND   what to run for a tool
  --failing FILE        a list of tests that are known to fail
  --table               only count, for each path";

struct Config {
    paths: Vec<PathBuf>,
    tools: Tools,
    threads: usize,
    /// The folder for temporary files. Without one they are removed at the end.
    work: Option<PathBuf>,
    show_all: bool,
    show_logs: bool,
    table: bool,
    /// The tests that are known to fail.
    failing: Option<BTreeSet<String>>,
}

/// Runs the tool. The result is its exit code.
pub fn run(args: impl IntoIterator<Item = String>) -> Result<u8, String> {
    let config = read_options(args)?;
    let own = std::env::temp_dir().join(format!("forklift-lit-{}", std::process::id()));
    let work = config.work.clone().unwrap_or(own);
    let seen = |report: &Report| {
        let bad = report.ending.is_bad() && !config.table && !config.expects(report);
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
    let reports = forklift_lit::run(&config.paths, &config.tools, &work, config.threads, seen);
    if config.work.is_none() && work.exists() {
        std::fs::remove_dir_all(&work)
            .map_err(|error| format!("{TOOL}: {}: {error}", work.display()))?;
    }
    let reports = reports?;
    if config.table {
        print!("{}", table(&config.paths, &reports));
        return Ok(u8::from(reports.iter().any(|report| report.ending.is_bad())));
    }
    Ok(u8::from(!config.summary(&reports)))
}

impl Config {
    /// Whether a test is in the list of those that fail.
    fn expects(&self, report: &Report) -> bool {
        self.failing.as_ref().is_some_and(|failing| failing.contains(&report.name))
    }
    /// Tells how many tests ended in which way, and whether all is as expected.
    fn summary(&self, reports: &[Report]) -> bool {
        let mut counts: BTreeMap<Ending, usize> = BTreeMap::new();
        reports.iter().for_each(|report| *counts.entry(report.ending).or_default() += 1);
        let words: Vec<_> =
            counts.iter().map(|(ending, count)| format!("{count} {}", ending.name())).collect();
        println!("{}", words.join(", "));
        let mended: Vec<_> = reports
            .iter()
            .filter(|report| !report.ending.is_bad() && self.expects(report))
            .map(|report| report.name.as_str())
            .collect();
        if !mended.is_empty() {
            println!("listed as failing, but they don't fail:\n{}", mended.join("\n"));
        }
        let new = reports.iter().any(|report| report.ending.is_bad() && !self.expects(report));
        !new && mended.is_empty()
    }
    /// Reads one option.
    fn read(&mut self, options: &mut Options, given: &Given) -> Result<(), String> {
        match given.name.as_str() {
            "" => self.paths.extend(given.value.as_ref().map(PathBuf::from)),
            "a" => self.show_all = options.flag(given)?,
            "v" => self.show_logs = options.flag(given)?,
            "table" => self.table = options.flag(given)?,
            "failing" => {
                let path = options.value(given)?;
                let text = std::fs::read_to_string(&path)
                    .map_err(|error| format!("{TOOL}: {path}: {error}"))?;
                self.failing = Some(text.lines().map(str::to_owned).collect());
            }
            "j" => self.threads = options.number(given)?,
            "timeout" => self.tools.timeout = Duration::from_secs(options.number(given)?),
            "work" => {
                let folder = std::path::absolute(options.value(given)?);
                self.work = Some(folder.map_err(|error| format!("{TOOL}: {error}"))?);
            }
            "tool" => {
                let value = options.value(given)?;
                let (name, command) = value
                    .split_once('=')
                    .ok_or_else(|| format!("{TOOL}: --tool needs NAME=COMMAND, not '{value}'"))?;
                let words = command.split_whitespace().map(str::to_owned).collect();
                self.tools.commands.insert(name.to_owned(), words);
            }
            _ => return Err(options.unknown(given)),
        }
        Ok(())
    }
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

fn read_options(args: impl IntoIterator<Item = String>) -> Result<Config, String> {
    let program = std::env::current_exe().map_err(|error| format!("{TOOL}: {error}"))?;
    let own = |command: &str| vec![program.display().to_string(), command.to_owned()];
    let commands = TOOLS.map(|(name, command)| (name.to_owned(), own(command)));
    let mut config = Config {
        paths: Vec::new(),
        tools: Tools { commands: commands.into(), timeout: Duration::from_secs(60) },
        threads: std::thread::available_parallelism().map_or(1, usize::from),
        work: None,
        show_all: false,
        show_logs: false,
        table: false,
        failing: None,
    };
    let mut options = Options::new(TOOL, args);
    while let Some(given) = options.next() {
        config.read(&mut options, &given)?;
    }
    if config.paths.is_empty() {
        return Err(USAGE.to_owned());
    }
    Ok(config)
}
