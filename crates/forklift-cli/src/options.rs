//! Reads the command line with clap. Three commands stand for tools of LLVM, and those have their own
//! ways: `-name` is the same as `--name`, a switch can have a value as in `-name=false`, and the last
//! of two equal options counts.

use std::error::Error as _;
use std::str::FromStr;

use clap::builder::{PossibleValuesParser, TypedValueParser};
use clap::error::{ContextKind, ContextValue, ErrorKind};
use clap::{Arg, ArgAction, Command, Parser};

/// Tools of LLVM, and the commands that stand for them.
pub const TOOLS: [(&str, &str); 3] =
    [("mlir-opt", "opt"), ("FileCheck", "filecheck"), ("split-file", "split-file")];

/// The words of the command line.
pub fn words() -> impl Iterator<Item = String> {
    std::env::args_os().map(|word| word.to_string_lossy().into_owned())
}

/// Reads a command line. `--help` prints what there is, and ends the program.
pub fn read<T: Parser>(args: impl IntoIterator<Item = String>) -> Result<T, String> {
    let mut args: Vec<_> = args.into_iter().collect();
    let mut command = T::command();
    let given = args.get(1).cloned().unwrap_or_default();
    let tool = TOOLS.iter().find(|(_, name)| *name == given);
    if let Some((_, name)) = tool {
        let rest = args.split_off(2);
        command = command.mut_subcommand(name, |options| {
            let help = "OVERVIEW: {about-with-newline}\n{usage-heading} {usage}\n\n{all-args}";
            let options = options.mut_args(as_in_llvm).help_template(help);
            args.extend(with_two_dashes(&options, rest));
            options
        });
    }
    let matches = command.try_get_matches_from(args);
    let config = matches.and_then(|matches| T::from_arg_matches(&matches));
    config.map_err(|error| explain(tool.map(|(tool, _)| tool), &error))
}

fn as_in_llvm(arg: Arg) -> Arg {
    let id = arg.get_id().clone();
    match arg.get_action() {
        _ if arg.is_positional() => arg,
        ArgAction::SetTrue => {
            let is_on = arg.get_default_values().iter().any(|value| value == "true");
            arg.action(ArgAction::Set)
                .num_args(0..=1)
                .require_equals(true)
                .default_value(if is_on { "true" } else { "false" })
                .default_missing_value("true")
                .value_parser(switch)
                .value_name("true|false")
                .hide_default_value(!is_on)
                .overrides_with(id)
        }
        ArgAction::Set => arg.allow_hyphen_values(true).overrides_with(id),
        ArgAction::Append => arg.allow_hyphen_values(true),
        _ => arg,
    }
}

/// Writes options as clap wants them: with one dash before a letter, and two before a word.
fn with_two_dashes(options: &Command, args: Vec<String>) -> Vec<String> {
    let mut all = Vec::new();
    let mut args = args.into_iter();
    while let Some(arg) = args.next() {
        if arg == "--" {
            all.push(arg);
            break;
        }
        let name = arg.strip_prefix("--").or(arg.strip_prefix('-')).unwrap_or_default();
        if name.is_empty() {
            all.push(arg);
            continue;
        }
        let word = name.split('=').next().unwrap_or(name);
        let option = find(options, name, word);
        if let Some(letter) = option.filter(|arg| is_list(arg)).and_then(Arg::get_short) {
            all.extend([format!("-{letter}"), name[letter.len_utf8()..].to_owned()]);
            continue;
        }
        all.push(format!("{}{name}", if word.len() == 1 { "-" } else { "--" }));
        // The value stays as it is, even if it looks like an option.
        let value_follows = word == name && option.is_some_and(has_value);
        all.extend(if value_follows { args.next() } else { None });
    }
    all.extend(args);
    all
}

/// The option with a name. If a letter can be given many times, then its value stands right behind
/// it, as in `-DNAME`.
fn find<'c>(options: &'c Command, name: &str, word: &str) -> Option<&'c Arg> {
    let is_this = |arg: &&Arg| {
        let is_letter = arg.get_short().is_some_and(|letter| word == letter.to_string());
        is_letter || arg.get_long_and_visible_aliases().is_some_and(|all| all.contains(&word))
    };
    let begins =
        |arg: &&Arg| is_list(arg) && arg.get_short().is_some_and(|letter| name.starts_with(letter));
    options.get_arguments().find(is_this).or_else(|| options.get_arguments().find(begins))
}

fn is_list(arg: &Arg) -> bool {
    matches!(arg.get_action(), ArgAction::Append)
}

fn has_value(arg: &Arg) -> bool {
    let is_value = matches!(arg.get_action(), ArgAction::Set | ArgAction::Append);
    is_value && !arg.is_require_equals_set()
}

/// Says what is wrong with a command line. LLVM's tests look for its words about wrong values. About
/// everything else clap says more.
fn explain(tool: Option<&&str>, error: &clap::Error) -> String {
    let context = |kind| match error.get(kind) {
        Some(ContextValue::String(text)) => text.as_str(),
        _ => "",
    };
    let problem = match (error.kind(), context(ContextKind::InvalidValue)) {
        (ErrorKind::DisplayHelp | ErrorKind::DisplayVersion, _) => error.exit(),
        (ErrorKind::InvalidValue, "") => "requires a value!".to_owned(),
        (ErrorKind::InvalidValue, value) => format!("Cannot find option named '{value}'!"),
        (ErrorKind::ValueValidation, _) => {
            error.source().map(ToString::to_string).unwrap_or_default()
        }
        _ => return error.to_string().trim_end().to_owned(),
    };
    let Some(tool) = tool else { return error.to_string().trim_end().to_owned() };
    // Such as `--dump-input <WHEN>`.
    let option = context(ContextKind::InvalidArg).split([' ', '[']).next().unwrap_or_default();
    format!("{tool}: for the {option} option: {problem}")
}

/// Whether a switch is on.
fn switch(text: &str) -> Result<bool, String> {
    match text {
        "" | "true" | "TRUE" | "True" | "1" => Ok(true),
        "false" | "FALSE" | "False" | "0" => Ok(false),
        _ => Err(format!("'{text}' is invalid value for boolean argument! Try 0 or 1")),
    }
}

/// Reads a number.
pub fn number<T: FromStr>(text: &str) -> Result<T, String> {
    text.parse().map_err(|_| format!("'{text}' value invalid for uint argument!"))
}

/// Reads one of a few words, each of which has a meaning.
pub fn one_of<T: Copy + Send + Sync + 'static>(
    words: &'static [(&'static str, T)],
) -> impl TypedValueParser<Value = T> {
    PossibleValuesParser::new(words.iter().map(|(word, _)| *word)).try_map(|given| {
        let found = words.iter().find(|(word, _)| *word == given);
        found.map(|(_, meaning)| *meaning).ok_or("no such word")
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[derive(Parser)]
    enum Tool {
        Opt(Config),
    }

    #[derive(clap::Args, Debug, PartialEq, Default)]
    struct Config {
        file: Option<String>,
        #[arg(short)]
        output: Option<String>,
        #[arg(short = 'D')]
        defines: Vec<String>,
        #[arg(long)]
        only_this: bool,
        #[arg(long, default_value = "true")]
        and_that: bool,
        #[arg(long, value_parser = number::<usize>)]
        count: Option<usize>,
    }

    fn given(args: &str) -> Result<Config, String> {
        let args = ["forklift", "opt"].into_iter().chain(args.split_whitespace());
        read(args.map(str::to_owned)).map(|Tool::Opt(config)| config)
    }

    #[test]
    fn as_llvm_writes_them() {
        let (file, output) = (Some("a".to_owned()), Some("-".to_owned()));
        let usual = || Config { and_that: true, ..Config::default() };
        assert_eq!(given(""), Ok(usual()));
        assert_eq!(given("-only-this a"), Ok(Config { only_this: true, file, ..usual() }));
        assert_eq!(given("--only-this=0 -and-that=false"), Ok(Config::default()));
        assert_eq!(given("-only-this -only-this=false"), Ok(usual()));
        assert_eq!(given("-o b --o -"), Ok(Config { output: output.clone(), ..usual() }));
        assert_eq!(given("-o=-"), Ok(Config { output, ..usual() }));
        assert_eq!(given("-count=1 --count 2"), Ok(Config { count: Some(2), ..usual() }));
        let defines = ["A=-b", "", "=c"].map(str::to_owned).to_vec();
        assert_eq!(given("-DA=-b -D --D=c"), Ok(Config { defines, ..usual() }));
        let (file, output) = (Some("-only-this".to_owned()), Some("-b".to_owned()));
        assert_eq!(given("-o -b -- -only-this"), Ok(Config { file, output, ..usual() }));
    }

    #[test]
    fn mistakes() {
        for (args, message) in [
            ("-o", "for the -o option: requires a value!"),
            ("-count=-1", "for the --count option: '-1' value invalid for uint argument!"),
            (
                "-only-this=x",
                "for the --only-this option: \
                 'x' is invalid value for boolean argument! Try 0 or 1",
            ),
        ] {
            assert_eq!(given(args), Err(format!("mlir-opt: {message}")));
        }
        assert!(given("-only-thsi").unwrap_err().contains("'--only-this'"));
        assert!(given("a b").is_err());
    }
}
