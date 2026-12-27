//! `lit`: runs the commands that stand in test files.
//!
//! A test is a file with lines such as `// RUN: mlir-opt %s | FileCheck %s`. It passes if all
//! of its commands end well. The commands are read by a small shell of our own, which knows what
//! MLIR's tests use and refuses everything else by name.

mod run;
mod script;
mod shell;
mod suite;

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::Instant;

pub use run::Tools;
use run::{Shell, places};
use script::{Script, Substitutions, holds};
use suite::Test;

/// How a test ended.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug)]
pub enum Ending {
    /// As expected.
    Pass,
    /// It failed, which is what the test says that it does.
    ExpectedFail,
    /// It can't run here.
    Unsupported,
    /// The settings say that it isn't run, and why.
    Skipped,
    /// Not as expected.
    Fail,
    /// It passed, though the test says that it fails.
    UnexpectedPass,
    /// The test file makes no sense.
    Unresolved,
}

impl Ending {
    /// The word for it that lit uses.
    pub fn name(self) -> &'static str {
        match self {
            Self::Pass => "PASS",
            Self::ExpectedFail => "XFAIL",
            Self::Unsupported => "UNSUPPORTED",
            Self::Skipped => "SKIPPED",
            Self::Fail => "FAIL",
            Self::UnexpectedPass => "XPASS",
            Self::Unresolved => "UNRESOLVED",
        }
    }
    /// Whether something is wrong.
    pub fn is_bad(self) -> bool {
        self >= Self::Fail
    }
}

/// A test that was run.
pub struct Report {
    /// Its path from the topmost folder of its suite on.
    pub name: String,
    /// The number of the path, among those given, that it was found in.
    pub group: usize,
    /// How it ended.
    pub ending: Ending,
    /// What the commands printed, or why the test didn't run.
    pub log: String,
}

/// Runs the tests in files and folders, some at a time. Temporary files go to `work`. The
/// reports are in the order of the names, and `seen` is told about each one as it comes.
pub fn run(
    paths: &[PathBuf],
    tools: &Tools,
    work: &Path,
    threads: usize,
    seen: impl Fn(&Report) + Sync,
) -> Result<Vec<Report>, String> {
    let tests = suite::find(paths)?;
    let next = AtomicUsize::new(0);
    let reports = Mutex::new(Vec::new());
    let worker = || {
        while let Some(test) = tests.get(next.fetch_add(1, Ordering::Relaxed)) {
            let report = test.run(tools, work);
            seen(&report);
            reports.lock().unwrap_or_else(|poison| poison.into_inner()).push(report);
        }
    };
    std::thread::scope(|scope| {
        for _ in 0..threads.max(1) {
            scope.spawn(worker);
        }
    });
    let mut reports = reports.into_inner().unwrap_or_else(|poison| poison.into_inner());
    reports.sort_by(|one, other| (one.group, &one.name).cmp(&(other.group, &other.name)));
    Ok(reports)
}

impl Test {
    fn run(&self, tools: &Tools, work: &Path) -> Report {
        let (ending, log) =
            self.outcome(tools, work).unwrap_or_else(|error| (Ending::Unresolved, error));
        Report { name: self.name.clone(), group: self.group, ending, log }
    }
    fn outcome(&self, tools: &Tools, work: &Path) -> Result<(Ending, String), String> {
        if let Some(reason) = self.settings.skip.get(&self.name) {
            return Ok((Ending::Skipped, format!("{reason}\n")));
        }
        let text = std::fs::read(&self.path).map_err(|error| error.to_string())?;
        let script = Script::new(&String::from_utf8_lossy(&text))?;
        let features = &self.settings.features;
        for condition in &script.requires {
            if !holds(condition, features)? {
                return Ok((Ending::Unsupported, format!("it requires {condition}\n")));
            }
        }
        for condition in &script.unsupported {
            if holds(condition, features)? {
                return Ok((Ending::Unsupported, format!("it doesn't support {condition}\n")));
            }
        }
        let mut fails = false;
        for condition in &script.fails {
            fails |= condition == "*" || holds(condition, features)?;
        }
        let (good, log) = self.commands(&script, tools, work)?;
        let ending = match (good, fails) {
            (true, false) => Ending::Pass,
            (false, false) => Ending::Fail,
            (true, true) => Ending::UnexpectedPass,
            (false, true) => Ending::ExpectedFail,
        };
        Ok((ending, log))
    }
    fn commands(
        &self,
        script: &Script,
        tools: &Tools,
        work: &Path,
    ) -> Result<(bool, String), String> {
        let (folder, base) = places(work, &self.name).map_err(|error| error.to_string())?;
        let commands = script.commands(self.names(&base))?;
        let mut environment: BTreeMap<_, _> = std::env::vars().collect();
        environment.extend(self.settings.environment.clone());
        let end = Instant::now() + tools.timeout;
        let mut shell = Shell { tools, folder: &folder, environment, end, log: String::new() };
        for command in commands {
            shell.log += &format!("# RUN: at line {}\n", command.line);
            let good = shell.run(&command.text);
            if !good.map_err(|error| format!("line {}: {error}\n", command.line))? {
                return Ok((false, shell.log));
            }
        }
        Ok((true, shell.log))
    }
    /// The names that every test may use, after those of the settings.
    fn names(&self, base: &Path) -> Substitutions {
        let text = |path: &Path| path.display().to_string();
        let source = text(&self.path);
        let folder = text(self.path.parent().unwrap_or(&self.path));
        let temporary = format!("{}.tmp", text(base));
        let file = |path: Option<&std::ffi::OsStr>| path.unwrap_or_default().display().to_string();
        let mut names = self.settings.substitutions.clone();
        names.extend(
            [
                ("%basename_t", file(base.file_name())),
                ("%{s:basename}", file(self.path.file_name())),
                ("%{s:stem}", file(self.path.file_stem())),
                ("%{t:stem}", file(base.file_name())),
            ]
            .map(|(name, value)| (name.to_owned(), value)),
        );
        for (letter, path) in
            [("s", source), ("S", folder.clone()), ("p", folder), ("t", temporary)]
        {
            names.push((format!("%{letter}"), path.clone()));
            names.push((format!("%/{letter}"), path));
        }
        names
    }
}
