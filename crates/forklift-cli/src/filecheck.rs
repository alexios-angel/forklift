//! `forklift filecheck`: LLVM's `FileCheck`.

use std::fmt::Display;
use std::io::{Read as _, Write as _};

use clap::Args;
use forklift_filecheck::{Ending, Filter, Output, Request, When};

use crate::options::{self, number, one_of};

const TOOL: &str = "FileCheck";
/// What the tool returns if it can't check anything.
const INVALID: u8 = 2;

/// The options of the tool.
#[derive(Args)]
pub struct Config {
    /// The file with the patterns
    check_file: Option<String>,
    /// The file to check; standard input if it is `-` or left out
    #[arg(long, value_name = "FILE", default_value = "-")]
    input_file: String,
    /// The words that begin a pattern, instead of CHECK
    #[arg(long, value_name = "WORDS", visible_alias = "check-prefixes", value_delimiter = ',')]
    check_prefix: Vec<String>,
    /// The words that begin a comment, instead of COM and RUN
    #[arg(long, value_name = "WORDS", value_delimiter = ',')]
    comment_prefixes: Vec<String>,
    /// Let some of those words be missing from the file with the patterns
    #[arg(long)]
    allow_unused_prefixes: bool,
    /// A variable that patterns can use; `#NAME` for one that is a number
    #[arg(short = 'D', value_name = "NAME=VALUE")]
    defines: Vec<String>,
    /// Forget variables without a `$` at each label
    #[arg(long)]
    enable_var_scope: bool,
    /// A pattern that may not stand anywhere between the matches
    #[arg(long, value_name = "PATTERN")]
    implicit_check_not: Vec<String>,
    /// Let patterns with `-DAG` match the same text
    #[arg(long)]
    allow_deprecated_dag_overlap: bool,
    /// Let the input be empty
    #[arg(long)]
    allow_empty: bool,
    /// Don't tell capital and small letters apart
    #[arg(long)]
    ignore_case: bool,
    /// A pattern has to match a whole line
    #[arg(long)]
    match_full_lines: bool,
    /// Blanks have to be the same
    #[arg(long)]
    strict_whitespace: bool,
    /// When to show the input; `help` explains what is shown
    #[arg(long, value_name = "WHEN", value_parser = one_of(&DUMPS))]
    dump_input: Vec<Dump>,
    /// Which lines of the input to show
    #[arg(long, value_name = "WHICH", value_parser = one_of(&FILTERS))]
    dump_input_filter: Vec<Filter>,
    /// How many lines to show around those [default: 5]
    #[arg(long, value_name = "N", value_parser = number::<usize>)]
    dump_input_context: Vec<usize>,
    /// The least width of the labels before the lines
    #[arg(long, value_name = "N", default_value = "0", value_parser = number::<usize>)]
    dump_input_label_width: usize,
    /// Use colours
    #[arg(long)]
    color: bool,
    /// Tell what was found
    #[arg(short)]
    verbose: bool,
    /// Tell everything
    #[arg(long = "vv")]
    very_verbose: bool,
}

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Dump {
    When(When),
    Explain,
}

const DUMPS: [(&str, Dump); 4] = [
    ("never", Dump::When(When::Never)),
    ("fail", Dump::When(When::Fail)),
    ("always", Dump::When(When::Always)),
    ("help", Dump::Explain),
];

const FILTERS: [(&str, Filter); 4] = [
    ("error", Filter::Error),
    ("annotation", Filter::Annotation),
    ("annotation-full", Filter::AnnotationFull),
    ("all", Filter::All),
];

/// The options that the environment gives.
pub fn usual_options() -> Vec<String> {
    split_words(&std::env::var("FILECHECK_OPTS").unwrap_or_default())
}

/// Runs the tool. The result is its exit code.
pub fn run(config: &Config) -> u8 {
    // The strongest of several values counts.
    let dump = match config.dump_input.iter().max() {
        Some(Dump::Explain) => {
            print!("{}", explanation(config.color));
            return 0;
        }
        Some(Dump::When(when)) => *when,
        None => When::default(),
    };
    let Some(path) = &config.check_file else { return invalid("<check-file> not specified") };
    for define in &config.defines {
        let missing = match define.find('=') {
            _ if define.is_empty() => {
                eprintln!("{TOOL}: for the -D option: requires a value!");
                return 1;
            }
            None => "equal sign",
            Some(0) => "variable name",
            Some(_) => continue,
        };
        return invalid(format!("Missing {missing} in command-line definition '-D{define}'"));
    }
    match read(path) {
        Ok(check) => config.check((name(path), &check), dump),
        Err(error) => invalid(format!("Could not open check file '{path}': {error}")),
    }
}

impl Config {
    fn request(&self, dump: When) -> Request {
        Request {
            check_prefixes: self.check_prefix.clone(),
            comment_prefixes: self.comment_prefixes.clone(),
            implicit_check_not: self.implicit_check_not.clone(),
            defines: self.defines.clone(),
            allow_unused_prefixes: self.allow_unused_prefixes,
            strict_whitespace: self.strict_whitespace,
            ignore_case: self.ignore_case,
            match_full_lines: self.match_full_lines,
            enable_var_scope: self.enable_var_scope,
            allow_dag_overlap: self.allow_deprecated_dag_overlap,
            verbose: self.verbose || self.very_verbose,
            very_verbose: self.very_verbose,
            dump,
            filter: self.dump_input_filter.iter().max().copied(),
            context: self.dump_input_context.iter().max().copied().unwrap_or(5),
            label_width: self.dump_input_label_width,
        }
    }
    fn check(&self, check_file: (&str, &[u8]), dump: When) -> u8 {
        let path = &self.input_file;
        let name = name(path);
        let input = || match read(path) {
            Err(error) => Err(format!("Could not open input file '{name}': {error}\n")),
            Ok(text) if text.is_empty() && !self.allow_empty => Err(format!(
                "FileCheck error: '{name}' is empty.\nFileCheck command line:  {TOOL} {}\n",
                options::words().skip(2).collect::<Vec<_>>().join(" ")
            )),
            Ok(text) => Ok(text),
        };
        let mut out = Output { color: self.color, ..Output::default() };
        let ending = self.request(dump).run(check_file, name, input, &mut out);
        // Nothing can be told if stderr is closed.
        let _ = std::io::stderr().write_all(&out.bytes);
        match ending {
            Ending::Good => 0,
            Ending::Bad => 1,
            Ending::Invalid => INVALID,
        }
    }
}

fn invalid(message: impl Display) -> u8 {
    eprintln!("{message}");
    INVALID
}

fn name(path: &str) -> &str {
    if path == "-" { "<stdin>" } else { path }
}

fn read(path: &str) -> Result<Vec<u8>, String> {
    let mut text = Vec::new();
    let result = match path {
        "-" => std::io::stdin().read_to_end(&mut text).map(|_| text),
        path => std::fs::read(path),
    };
    result.map_err(|error| match error.kind() {
        std::io::ErrorKind::NotFound => "No such file or directory".to_owned(),
        _ => error.to_string(),
    })
}

/// Splits the text of `FILECHECK_OPTS` as a shell does: at blanks that aren't quoted.
fn split_words(text: &str) -> Vec<String> {
    let mut words = Vec::new();
    let mut word: Option<String> = None;
    let mut quote = None;
    let mut chars = text.chars();
    while let Some(char) = chars.next() {
        match char {
            _ if quote == Some(char) => quote = None,
            '\\' if quote != Some('\'') => word.get_or_insert_default().extend(chars.next()),
            '"' | '\'' if quote.is_none() => {
                quote = Some(char);
                word.get_or_insert_default();
            }
            _ if quote.is_none() && char.is_whitespace() => words.extend(word.take()),
            _ => word.get_or_insert_default().push(char),
        }
    }
    words.extend(word);
    words
}

/// The answer to `-dump-input=help`, where names in angle brackets stand for the codes of a terminal.
fn explanation(color: bool) -> String {
    let codes = [
        ("<green>", "\x1b[0;1;32m"),
        ("<red>", "\x1b[0;1;31m"),
        ("<magenta>", "\x1b[0;1;35m"),
        ("<cyan>", "\x1b[0;1;36m"),
        ("<on-cyan>", "\x1b[0;1;46m"),
        ("<bold>", "\x1b[1m"),
        ("<end>", "\x1b[0m"),
    ];
    codes.iter().fold(include_str!("dump-help.txt").to_owned(), |text, (name, code)| {
        text.replace(name, if color { code } else { "" })
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn splits_like_a_shell() {
        assert_eq!(split_words(" -v  -D'A=b c' \"x\\\"y\" ''"), ["-v", "-DA=b c", "x\"y", ""]);
    }
}
