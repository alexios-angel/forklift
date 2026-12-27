//! `forklift filecheck`: LLVM's `FileCheck`.

use std::fmt::Display;
use std::io::{Read as _, Write as _};

use forklift_filecheck::{Ending, Filter, Output, Request, When};

use crate::options::{Given, Options};

const TOOL: &str = "FileCheck";
/// What the tool returns if it can't check anything.
const INVALID: u8 = 2;

struct Config {
    request: Request,
    check_file: Option<String>,
    input: Option<String>,
    allow_empty: bool,
    color: bool,
    explain_dump: bool,
    dump: Option<When>,
    context: Option<usize>,
}

/// Runs the tool. The result is its exit code.
pub fn run(args: impl IntoIterator<Item = String>) -> Result<u8, String> {
    let args: Vec<_> = args.into_iter().collect();
    let more = std::env::var("FILECHECK_OPTS").unwrap_or_default();
    let config = read_options(split_words(&more).into_iter().chain(args.iter().cloned()))?;
    if config.explain_dump {
        print!("{}", explanation(config.color));
        return Ok(0);
    }
    let Some(check_file) = &config.check_file else {
        return invalid("<check-file> not specified");
    };
    for define in &config.request.defines {
        let missing = match define.find('=') {
            None => "equal sign",
            Some(0) => "variable name",
            Some(_) => continue,
        };
        return invalid(format!("Missing {missing} in command-line definition '-D{define}'"));
    }
    match read(check_file) {
        Ok(check) => Ok(config.check((name(check_file), &check), &args)),
        Err(error) => invalid(format!("Could not open check file '{check_file}': {error}")),
    }
}

impl Config {
    fn check(&self, check_file: (&str, &[u8]), args: &[String]) -> u8 {
        let path = self.input.as_deref().unwrap_or("-");
        let name = name(path);
        let input = || match read(path) {
            Err(error) => Err(format!("Could not open input file '{name}': {error}\n")),
            Ok(text) if text.is_empty() && !self.allow_empty => Err(format!(
                "FileCheck error: '{name}' is empty.\nFileCheck command line:  {TOOL} {}\n",
                args.join(" ")
            )),
            Ok(text) => Ok(text),
        };
        let mut out = Output { color: self.color, ..Output::default() };
        let ending = self.request.run(check_file, name, input, &mut out);
        // Nothing can be told if stderr is closed.
        let _ = std::io::stderr().write_all(&out.bytes);
        match ending {
            Ending::Good => 0,
            Ending::Bad => 1,
            Ending::Invalid => INVALID,
        }
    }
}

fn invalid(message: impl Display) -> Result<u8, String> {
    eprintln!("{message}");
    Ok(INVALID)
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

fn read_options(args: impl IntoIterator<Item = String>) -> Result<Config, String> {
    let mut config = Config {
        request: Request::default(),
        check_file: None,
        input: None,
        allow_empty: false,
        color: false,
        explain_dump: false,
        dump: None,
        context: None,
    };
    let mut options = Options::new(TOOL, args).with_joined("D");
    while let Some(given) = options.next() {
        if let Some(flag) = flag(&mut config, &given.name) {
            *flag = options.flag(&given)?;
        } else {
            read_value(&mut config, &mut options, given)?;
        }
    }
    let request = &mut config.request;
    request.verbose |= request.very_verbose;
    request.dump = config.dump.unwrap_or_default();
    request.context = config.context.unwrap_or(5);
    Ok(config)
}

fn flag<'c>(config: &'c mut Config, name: &str) -> Option<&'c mut bool> {
    let request = &mut config.request;
    Some(match name {
        "allow-deprecated-dag-overlap" => &mut request.allow_dag_overlap,
        "allow-empty" => &mut config.allow_empty,
        "allow-unused-prefixes" => &mut request.allow_unused_prefixes,
        "color" => &mut config.color,
        "enable-var-scope" => &mut request.enable_var_scope,
        "ignore-case" => &mut request.ignore_case,
        "match-full-lines" => &mut request.match_full_lines,
        "strict-whitespace" => &mut request.strict_whitespace,
        "v" => &mut request.verbose,
        "vv" => &mut request.very_verbose,
        _ => return None,
    })
}

fn read_value(config: &mut Config, options: &mut Options, given: Given) -> Result<(), String> {
    let request = &mut config.request;
    let list = |value: String| value.split(',').map(str::to_owned).collect::<Vec<_>>();
    match given.name.as_str() {
        "" if config.check_file.is_some() => {
            return Err(format!("{TOOL}: Too many positional arguments specified!"));
        }
        "" => config.check_file = given.value,
        "check-prefix" | "check-prefixes" => {
            request.check_prefixes.extend(list(options.value(&given)?));
        }
        "comment-prefixes" => request.comment_prefixes.extend(list(options.value(&given)?)),
        "D" => request.defines.push(options.value(&given)?),
        "dump-input" => {
            let value = options.value(&given)?;
            if value == "help" {
                config.explain_dump = true;
                return Ok(());
            }
            let all = [("never", When::Never), ("fail", When::Fail), ("always", When::Always)];
            config.dump = config.dump.max(Some(choice(&given, &value, &all)?));
        }
        "dump-input-context" => {
            config.context = config.context.max(Some(options.number(&given)?));
        }
        "dump-input-filter" => {
            let all = [
                ("error", Filter::Error),
                ("annotation", Filter::Annotation),
                ("annotation-full", Filter::AnnotationFull),
                ("all", Filter::All),
            ];
            let filter = choice(&given, &options.value(&given)?, &all)?;
            request.filter = request.filter.max(Some(filter));
        }
        "dump-input-label-width" => request.label_width = options.number(&given)?,
        "implicit-check-not" => request.implicit_check_not.push(options.value(&given)?),
        "input-file" => config.input = Some(options.value(&given)?),
        _ => return Err(options.unknown(&given)),
    }
    Ok(())
}

fn choice<T: Copy>(given: &Given, value: &str, all: &[(&str, T)]) -> Result<T, String> {
    let found = all.iter().find(|(name, _)| *name == value).map(|(_, choice)| *choice);
    let name = &given.name;
    let missing =
        || format!("{TOOL}: for the --{name} option: Cannot find option named '{value}'!");
    found.ok_or_else(missing)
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
