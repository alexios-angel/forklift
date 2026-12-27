//! Finds tests, and the settings for them.
//!
//! LLVM keeps the settings in Python files named `lit.cfg.py`. Here they are in `lit.toml` files:
//! each one holds for its folder and all folders below, on top of those from further up.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use serde::Deserialize;

const FILE: &str = "lit.toml";

/// The settings of a folder.
#[derive(Clone, Default)]
pub struct Settings {
    /// The ends of the names of test files.
    suffixes: Vec<String>,
    /// The names of files and folders that hold no tests.
    exclude: Vec<String>,
    /// The names that are true in conditions such as `REQUIRES:`.
    pub features: Vec<String>,
    pub environment: BTreeMap<String, String>,
    /// Names in commands, and what stands for them. They are replaced in this order.
    pub substitutions: Vec<(String, String)>,
    /// The tests that aren't run, by their paths from the topmost folder on, and why.
    pub skip: Arc<BTreeMap<String, String>>,
}

/// What a `lit.toml` may say. A list replaces the one from further up, and a table adds to it.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct File {
    suffixes: Option<Vec<String>>,
    exclude: Option<Vec<String>>,
    features: Option<Vec<String>>,
    #[serde(default)]
    environment: BTreeMap<String, String>,
    #[serde(default)]
    substitutions: BTreeMap<String, String>,
    /// A file with a line `path: reason` for each test that isn't run.
    skip: Option<String>,
}

/// A test file with its settings.
pub struct Test {
    pub path: PathBuf,
    /// The path for messages, from the topmost folder with a `lit.toml` on.
    pub name: String,
    /// The number of the path that it was found in.
    pub group: usize,
    pub settings: Arc<Settings>,
}

impl Settings {
    /// Adds what the `lit.toml` in a folder says, if there is one.
    fn with(self: &Arc<Self>, folder: &Path) -> Result<Arc<Self>, String> {
        let path = folder.join(FILE);
        if !path.exists() {
            return Ok(Arc::clone(self));
        }
        let failed = |error: &dyn std::fmt::Display| format!("{}: {error}", path.display());
        let text = std::fs::read_to_string(&path).map_err(|error| failed(&error))?;
        let file: File = toml::from_str(&text).map_err(|error| failed(&error))?;
        let mut settings = Self::clone(self);
        settings.suffixes = file.suffixes.unwrap_or(settings.suffixes);
        settings.exclude = file.exclude.unwrap_or(settings.exclude);
        settings.features = file.features.unwrap_or(settings.features);
        settings.environment.extend(file.environment);
        settings.substitutions.extend(file.substitutions);
        if let Some(name) = file.skip {
            let path = folder.join(name);
            let text = std::fs::read_to_string(&path)
                .map_err(|error| format!("{}: {error}", path.display()))?;
            let lines = text.lines().filter_map(|line| line.split_once(": "));
            let skip = lines.map(|(path, reason)| (path.to_owned(), reason.to_owned()));
            settings.skip = Arc::new(skip.collect());
        }
        Ok(Arc::new(settings))
    }
    fn has_test(&self, name: &str) -> bool {
        self.suffixes.iter().any(|suffix| name.ends_with(suffix.as_str()))
    }
    fn excludes(&self, name: &str) -> bool {
        name.starts_with('.') || self.exclude.iter().any(|exclude| exclude == name)
    }
}

/// Finds the tests in files and folders, in the order of their names.
pub fn find(paths: &[PathBuf]) -> Result<Vec<Test>, String> {
    let mut tests = Vec::new();
    for (group, path) in paths.iter().enumerate() {
        let path = path.canonicalize().map_err(|error| format!("{}: {error}", path.display()))?;
        let folder = if path.is_dir() { path.as_path() } else { path.parent().unwrap_or(&path) };
        let mut above: Vec<_> =
            folder.ancestors().filter(|folder| folder.join(FILE).exists()).collect();
        above.reverse();
        let Some(root) = above.first() else {
            return Err(format!("{}: there is no {FILE} here or above", path.display()));
        };
        let start = Arc::<Settings>::default();
        let settings = above.iter().try_fold(start, |settings, folder| settings.with(folder))?;
        let before = tests.len();
        if path.is_dir() {
            search(root, folder, &settings, &mut tests)?;
        } else {
            tests.push(Test::new(root, path.clone(), settings));
        }
        if tests.len() == before {
            return Err(format!("{}: there are no tests here", path.display()));
        }
        tests[before..].iter_mut().for_each(|test| test.group = group);
    }
    Ok(tests)
}

impl Test {
    fn new(root: &Path, path: PathBuf, settings: Arc<Settings>) -> Self {
        let name = path.strip_prefix(root).unwrap_or(&path).display().to_string();
        Self { path, name, group: 0, settings }
    }
}

/// Finds the tests in a folder whose own settings are known.
fn search(
    root: &Path,
    folder: &Path,
    settings: &Arc<Settings>,
    tests: &mut Vec<Test>,
) -> Result<(), String> {
    let failed = |error: std::io::Error| format!("{}: {error}", folder.display());
    let entries = std::fs::read_dir(folder).map_err(failed)?;
    let mut paths = entries
        .map(|entry| entry.map(|entry| entry.path()))
        .collect::<Result<Vec<_>, _>>()
        .map_err(failed)?;
    paths.sort();
    for path in paths {
        let name = path.file_name().unwrap_or_default().to_string_lossy().into_owned();
        if settings.excludes(&name) {
            continue;
        }
        if path.is_dir() {
            search(root, &path, &settings.with(&path)?, tests)?;
        } else if settings.has_test(&name) {
            tests.push(Test::new(root, path, Arc::clone(settings)));
        }
    }
    Ok(())
}
