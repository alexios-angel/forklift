//! `FileCheck`: compares a text with the patterns in a check file.
//!
//! The directives, the messages and the dump of the input are those of LLVM's `FileCheck`, so
//! that tests written for it give the same answer here.
//!
//! Follows `llvm/lib/FileCheck/FileCheck.cpp` of LLVM 23.1.4.

mod check;
mod directives;
mod dump;
mod number;
mod pattern;
mod regex;
mod text;

use check::Checker;
use directives::Check;
use dump::Dump;
use number::{Problem, Unknown, Variables, block, variable_name};
pub use text::Output;
use text::{Piece, Texts};

/// What to check, and how.
#[derive(Default)]
#[expect(clippy::struct_excessive_bools, reason = "each is an option of the tool")]
pub struct Request {
    /// The words that begin a directive; `CHECK` if there are none.
    pub check_prefixes: Vec<String>,
    /// The words that begin a comment; `COM` and `RUN` if there are none.
    pub comment_prefixes: Vec<String>,
    /// Patterns that may not stand between the matches.
    pub implicit_check_not: Vec<String>,
    /// Variables, as `NAME=value` or `#NAME=expression`.
    pub defines: Vec<String>,
    /// Whether some prefixes may be missing from the check file.
    pub allow_unused_prefixes: bool,
    /// Whether blanks must be the same.
    pub strict_whitespace: bool,
    /// Whether capital and small letters are the same.
    pub ignore_case: bool,
    /// Whether a pattern must match a whole line.
    pub match_full_lines: bool,
    /// Whether a label ends the life of variables without a `$`.
    pub enable_var_scope: bool,
    /// Whether the matches of `-DAG` directives may overlap.
    pub allow_dag_overlap: bool,
    /// Whether to tell what was found.
    pub verbose: bool,
    /// Whether to tell everything.
    pub very_verbose: bool,
    /// When to show the input.
    pub dump: When,
    /// Which lines of the input to show. By default it depends on `dump`.
    pub filter: Option<Filter>,
    /// How many lines to show around those.
    pub context: usize,
    /// The least width of the labels.
    pub label_width: usize,
}

/// When to show the input.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Default)]
pub enum When {
    /// Never.
    Never,
    /// If something is wrong.
    #[default]
    Fail,
    /// Always.
    Always,
}

/// Which lines of the input to show.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Filter {
    /// Those where an error begins.
    Error,
    /// Those where an annotation begins.
    Annotation,
    /// Those with an annotation.
    AnnotationFull,
    /// All.
    All,
}

/// What stands before a pattern in the message about `-implicit-check-not`.
const IMPLICIT: &str = "-implicit-check-not='";

/// What the command line gives, as texts.
struct Given {
    implicit: Vec<String>,
    /// All definitions, and where each one is.
    defines: String,
    places: Vec<(usize, usize)>,
}

/// How a check ended.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Ending {
    /// The text is as expected.
    Good,
    /// The text isn't as expected.
    Bad,
    /// The check file or the request makes no sense.
    Invalid,
}

fn or<'r>(given: &'r [String], default: &[&'r str]) -> Vec<&'r str> {
    if given.is_empty() { default.to_vec() } else { given.iter().map(String::as_str).collect() }
}

impl Request {
    fn check_prefixes(&self) -> Vec<&str> {
        or(&self.check_prefixes, &["CHECK"])
    }
    fn comment_prefixes(&self) -> Vec<&str> {
        or(&self.comment_prefixes, &["COM", "RUN"])
    }
    fn validate(&self) -> Result<(), Problem> {
        // The user can also repeat a prefix that is there by default.
        let defaults = |given: &[String], all: Vec<&str>| match given.is_empty() {
            true => all.into_iter().map(str::to_owned).collect(),
            false => Vec::new(),
        };
        let mut seen = defaults(&self.check_prefixes, self.check_prefixes());
        seen.extend(defaults(&self.comment_prefixes, self.comment_prefixes()));
        let check = self.check_prefixes.iter().map(|prefix| ("check", prefix));
        let comment = self.comment_prefixes.iter().map(|prefix| ("comment", prefix));
        for (kind, prefix) in check.chain(comment) {
            let word = |byte: u8| byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_');
            let wrong = if prefix.is_empty() {
                "not be the empty string".to_owned()
            } else if !prefix.bytes().all(word) {
                format!(
                    "start with a letter and contain only alphanumeric characters, hyphens, and \
                     underscores: '{prefix}'"
                )
            } else if seen.contains(prefix) {
                format!("be unique among check and comment prefixes: '{prefix}'")
            } else {
                seen.push(prefix.clone());
                continue;
            };
            return Err(Problem::plain(format!("error: supplied {kind} prefix must {wrong}")));
        }
        Ok(())
    }
    /// Checks a text. Both files are given with their names; the text is asked for once the
    /// check file is read. The messages go to `out`.
    pub fn run(
        &self,
        (check_name, check_file): (&str, &[u8]),
        input_name: &str,
        input: impl FnOnce() -> Result<Vec<u8>, String>,
        out: &mut Output,
    ) -> Ending {
        if let Err(problem) = self.validate() {
            problem.show(&Texts::default(), out);
            return Ending::Invalid;
        }
        let check_file = self.clean(check_file);
        let given = self.given_texts();
        let mut texts = Texts::default();
        let mut variables = Variables::default();
        let checks = match self.read(check_name, &check_file, &given, &mut texts, &mut variables) {
            Ok(checks) => checks,
            Err(problems) => {
                problems.iter().for_each(|problem| problem.show(&texts, out));
                return Ending::Invalid;
            }
        };
        let input = match input() {
            Ok(input) => self.clean(&input),
            Err(message) => {
                out.print(message);
                return Ending::Invalid;
            }
        };
        self.check(input_name, &input, &checks, texts, variables, out)
    }
    /// Reads the check file, after the patterns and variables of the command line.
    fn read<'a>(
        &self,
        name: &str,
        text: &'a [u8],
        given: &'a Given,
        texts: &mut Texts<'a>,
        variables: &mut Variables<'a>,
    ) -> Result<Vec<Check<'a>>, Vec<Problem>> {
        let check_file = texts.add(name, text);
        let defines = texts.add("Global defines", given.defines.as_bytes());
        let mut problems = Vec::new();
        for (start, length) in &given.places {
            problems.extend(define(defines.skip(*start).first(*length), variables).err());
        }
        if !problems.is_empty() {
            return Err(problems);
        }
        variables.add_line();
        let implicit = given.implicit.iter().map(|text| {
            let pattern = texts.add("command line", text.as_bytes()).skip(IMPLICIT.len());
            pattern.first(pattern.bytes.len() - 1)
        });
        let implicit: Vec<_> = implicit.collect();
        directives::read(self, check_file, &implicit, variables).map_err(|problem| vec![problem])
    }
    fn check<'a>(
        &self,
        name: &str,
        input: &'a [u8],
        checks: &[Check<'a>],
        mut texts: Texts<'a>,
        variables: Variables<'a>,
        out: &mut Output,
    ) -> Ending {
        let check_name = texts.0[0].0.clone();
        let text = texts.add(name, input);
        let outcomes = (self.dump != When::Never).then(Vec::new);
        let mut checker = Checker { request: self, texts: &texts, variables, out, outcomes };
        let good = checker.check(checks, text);
        let outcomes = checker.outcomes.unwrap_or_default();
        if self.dump == When::Always || self.dump == When::Fail && !good {
            out.print(format!(
                "\nInput file: {name}\nCheck file: {check_name}\n\n-dump-input=help explains the \
                 following input dump.\n\n"
            ));
            self.dump(&texts).show(out, input, &outcomes);
        }
        if good { Ending::Good } else { Ending::Bad }
    }
    fn dump<'r, 'a>(&self, texts: &'r Texts<'a>) -> Dump<'r, 'a> {
        let default = if self.dump == When::Always { Filter::All } else { Filter::Error };
        Dump {
            texts,
            check_file: 0,
            first_implicit: 2,
            filter: self.filter.unwrap_or(default),
            context: self.context,
            label_width: self.label_width,
            verbose: self.verbose,
        }
    }
    /// Makes one space of all blanks that stand together, and one newline of `\r\n`.
    fn clean(&self, text: &[u8]) -> Vec<u8> {
        let mut clean = Vec::with_capacity(text.len());
        for (at, &byte) in text.iter().enumerate() {
            if byte == b'\r' && text.get(at + 1) == Some(&b'\n') {
                continue;
            }
            if self.strict_whitespace || !text::is_blank(byte) {
                clean.push(byte);
            } else if at == 0 || !text::is_blank(text[at - 1]) {
                clean.push(b' ');
            }
        }
        clean
    }
    /// Writes the patterns and definitions of the command line as texts that messages can point
    /// into.
    fn given_texts(&self) -> Given {
        let implicit = self.implicit_check_not.iter().map(|text| format!("{IMPLICIT}{text}'"));
        let mut given =
            Given { implicit: implicit.collect(), defines: String::new(), places: Vec::new() };
        let text = &mut given.defines;
        for (number, define) in (1..).zip(&self.defines) {
            *text += &format!("Global define #{number}: ");
            let Some(name) = define.strip_prefix('#') else {
                given.places.push((text.len(), define.len()));
                *text += &format!("{define}\n");
                continue;
            };
            let block = format!("#{}", name.replacen('=', ":", 1));
            *text += &format!("{define} (parsed as: [[");
            given.places.push((text.len(), block.len()));
            *text += &format!("{block}]])\n");
        }
        given
    }
}

/// Sets a variable that the command line defines.
fn define<'a>(mut text: Piece<'a>, variables: &mut Variables<'a>) -> Result<(), Problem> {
    let loose = |problem: Problem| Problem { blank_after: true, ..problem };
    if text.eat("#") {
        let block = block(text, false, None, variables)?;
        let value = block.expr.map(|expr| expr.value(variables)).transpose();
        let value = value.map_err(|reasons| {
            let reasons = reasons.into_iter().map(|reason| match reason {
                Unknown::Overflow => "overflow error".to_owned(),
                Unknown::Undefined(name) => format!("undefined variable: {}", name.text()),
            });
            Problem::plain(reasons.collect::<Vec<_>>().join("\n"))
        })?;
        if let Some((name, number)) = block.defines {
            variables.numbers[number].value = value;
            variables.names.insert(name, number);
        }
        return Ok(());
    }
    let whole = text.first(text.find("=").unwrap_or(0));
    let mut rest = whole;
    let (name, pseudo) = variable_name(&mut rest)?;
    if pseudo || !rest.is_empty() {
        let message = format!("invalid name in string variable definition '{}'", whole.text());
        return Err(loose(Problem::new(whole, message)));
    }
    if variables.names.contains_key(name.bytes) {
        let message = format!("numeric variable with name '{}' already exists", name.text());
        return Err(loose(Problem::new(name, message)));
    }
    variables.strings.insert(name.bytes, text.skip(whole.bytes.len() + 1));
    variables.string_names.insert(name.bytes);
    Ok(())
}
