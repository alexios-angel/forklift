//! Finds the commands in a test file, and what they need.
//!
//! Follows `llvm/utils/lit/lit/TestRunner.py` and `BooleanExpression.py` of LLVM 23.1.4.

use std::iter::Peekable;
use std::sync::LazyLock;

use logos::{Logos, SpannedIter};
use regex::Regex;

static KEYWORD: LazyLock<Regex> = LazyLock::new(|| {
    let keywords = "RUN:|XFAIL:|REQUIRES:|UNSUPPORTED:|ALLOW_RETRIES:|END\\.|DEFINE:|REDEFINE:";
    Regex::new(&format!("({keywords})(.*)")).expect("a constant")
});
static NAME: LazyLock<Regex> =
    LazyLock::new(|| Regex::new("^%\\{[_a-zA-Z][-_:0-9a-zA-Z]*\\}$").expect("a constant"));
static LINE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"%\(line(?: *([+-]) *(\d+))?\)").expect("a constant"));
static BRACED: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"\{\{(.+?)\}\}").expect("a constant"));

/// A test file.
#[derive(Default)]
pub struct Script {
    /// The commands and definitions, in the order of the file.
    steps: Vec<Step>,
    /// When the test is expected to fail, is to be run, and isn't.
    pub fails: Vec<String>,
    pub requires: Vec<String>,
    pub unsupported: Vec<String>,
}

struct Step {
    keyword: String,
    line: usize,
    text: String,
}

/// A command, with the number of its line in the file.
pub struct Run {
    pub line: usize,
    pub text: String,
}

/// Names and the texts that they stand for. They are replaced in this order.
pub type Substitutions = Vec<(String, String)>;

impl Step {
    fn continues(&self) -> bool {
        self.text.trim_end().ends_with('\\')
    }
    /// Adds a line to a step that ends in a backslash.
    fn extend(&mut self, text: &str) {
        let before = self.text.trim_end().trim_end_matches('\\');
        self.text = if self.keyword == "RUN:" {
            format!("{before}{}", text.trim_end())
        } else {
            format!("{} {}", before.trim_end(), text.trim_start())
        };
    }
}

impl Script {
    /// Reads the text of a test file.
    pub fn new(text: &str) -> Result<Self, String> {
        let mut script = Self::default();
        for (number, line) in (1..).zip(text.split('\n')) {
            let Some(found) = KEYWORD.captures(line.trim_end_matches('\r')) else { continue };
            let list = match &found[1] {
                "XFAIL:" => &mut script.fails,
                "REQUIRES:" => &mut script.requires,
                "UNSUPPORTED:" => &mut script.unsupported,
                "END." if found[2].trim().is_empty() => break,
                "END." => continue,
                "ALLOW_RETRIES:" => return Err("ALLOW_RETRIES isn't supported".to_owned()),
                keyword => {
                    script.step(keyword, number, &with_line(&found[2], number));
                    continue;
                }
            };
            list.extend(
                found[2]
                    .split(',')
                    .map(|word| word.trim().to_owned())
                    .filter(|word| !word.is_empty()),
            );
        }
        if let Some(step) = script.steps.iter().find(|step| step.continues()) {
            let Step { keyword, line, .. } = step;
            return Err(format!("unterminated '{keyword}' directive (with '\\') at line {line}"));
        }
        if !script.steps.iter().any(|step| step.keyword == "RUN:") {
            return Err("test has no 'RUN:' line".to_owned());
        }
        Ok(script)
    }
    fn step(&mut self, keyword: &str, line: usize, text: &str) {
        match self.steps.last_mut() {
            Some(last) if last.keyword == keyword && last.continues() => last.extend(text),
            _ => self.steps.push(Step { keyword: keyword.to_owned(), line, text: text.to_owned() }),
        }
    }
    /// The commands, with all names replaced.
    pub fn commands(&self, mut names: Substitutions) -> Result<Vec<Run>, String> {
        let mut commands = Vec::new();
        for step in &self.steps {
            if step.keyword == "RUN:" {
                commands.push(Run { line: step.line, text: replace(&step.text, &names)? });
            } else {
                define(step, &mut names)
                    .map_err(|error| format!("{error} at line {}", step.line))?;
            }
        }
        Ok(commands)
    }
}

/// Replaces `%(line)` and `%(line+1)`.
fn with_line(text: &str, line: usize) -> String {
    let replaced = LINE.replace_all(text, |found: &regex::Captures<'_>| {
        let offset: usize = found.get(2).map_or(0, |digits| digits.as_str().parse().unwrap_or(0));
        let back = found.get(1).is_some_and(|sign| sign.as_str() == "-");
        if back { line.saturating_sub(offset) } else { line + offset }.to_string()
    });
    replaced.into_owned()
}

/// Handles `DEFINE: %{name} = value` and `REDEFINE:`.
fn define(step: &Step, names: &mut Substitutions) -> Result<(), String> {
    let (name, value) =
        step.text.split_once('=').ok_or("substitution's definition does not contain '='")?;
    let (name, value) = (name.trim(), value.trim().to_owned());
    if !NAME.is_match(name) {
        return Err(format!("substitution name '{name}' is malformed"));
    }
    let existing = names.iter_mut().find(|(existing, _)| existing.contains(name));
    match (existing, step.keyword.as_str()) {
        (None, "DEFINE:") => names.insert(0, (name.to_owned(), value)),
        (Some(existing), "REDEFINE:") if existing.0 == name => existing.1 = value,
        (Some(_), _) => return Err(format!("substitution '{name}' is already defined")),
        (None, _) => return Err(format!("no substitution for '{name}' is defined")),
    }
    Ok(())
}

fn replace(text: &str, names: &Substitutions) -> Result<String, String> {
    const PERCENT: &str = "#_MARKER_#";
    let mut text = text.replace("%%", PERCENT);
    for unknown in ["%if ", "%{readfile:"] {
        if text.contains(unknown) {
            return Err(format!("'{unknown}' isn't supported"));
        }
    }
    for (name, value) in names {
        if text.contains(name) {
            text = text.replace(name, value).replace("%%", PERCENT);
        }
    }
    Ok(text.trim().replace(PERCENT, "%"))
}

/// Whether an expression such as `a && (b || !c)` holds, where the names that are listed are true.
pub fn holds(expression: &str, names: &[String]) -> Result<bool, String> {
    let mut condition = Condition { tokens: Token::lexer(expression).spanned().peekable(), names };
    let value = condition.any(0)?;
    match condition.tokens.next() {
        None => Ok(value),
        Some((_, at)) => {
            Err(format!("unexpected '{}' in expression '{expression}'", &expression[at]))
        }
    }
}

#[derive(Logos, Clone, Copy, PartialEq, Debug)]
#[logos(skip r"\s+")]
enum Token<'a> {
    #[token("(")]
    Open,
    #[token(")")]
    Close,
    #[token("&&")]
    And,
    #[token("||")]
    Or,
    #[token("!")]
    Not,
    /// A name, in which `{{...}}` is a regular expression.
    #[regex(r"([-+=._a-zA-Z0-9]+|\{\{([^}]|\}[^}])+\}\})+")]
    Name(&'a str),
}

struct Condition<'a> {
    tokens: Peekable<SpannedIter<'a, Token<'a>>>,
    names: &'a [String],
}

impl Condition<'_> {
    fn eat(&mut self, token: Token<'_>) -> bool {
        self.tokens.next_if(|next| next.0 == Ok(token)).is_some()
    }
    fn any(&mut self, depth: usize) -> Result<bool, String> {
        let mut value = self.all(depth)?;
        while self.eat(Token::Or) {
            value |= self.all(depth)?;
        }
        Ok(value)
    }
    fn all(&mut self, depth: usize) -> Result<bool, String> {
        let mut value = self.one(depth)?;
        while self.eat(Token::And) {
            value &= self.one(depth)?;
        }
        Ok(value)
    }
    fn one(&mut self, depth: usize) -> Result<bool, String> {
        if depth > 100 {
            return Err("expression is nested too deeply".to_owned());
        }
        if self.eat(Token::Not) {
            return Ok(!self.one(depth + 1)?);
        }
        if self.eat(Token::Open) {
            let value = self.any(depth + 1)?;
            let is_closed = self.eat(Token::Close);
            return if is_closed { Ok(value) } else { Err("expected: ')'".to_owned()) };
        }
        match self.tokens.next() {
            Some((Ok(Token::Name(name)), _)) => self.is_named(name),
            _ => Err("expected: '!', '(', '{{', or identifier".to_owned()),
        }
    }
    /// Whether a word, in which `{{...}}` is a regular expression, is one of the names.
    fn is_named(&self, word: &str) -> Result<bool, String> {
        let mut pattern = String::from("^(?:");
        let mut done = 0;
        for braced in BRACED.captures_iter(word) {
            let all = braced.get(0).map_or(done..done, |all| all.range());
            pattern += &regex::escape(&word[done..all.start]);
            pattern += &format!("(?:{})", &braced[1]);
            done = all.end;
        }
        pattern += &regex::escape(&word[done..]);
        pattern += ")$";
        let pattern = Regex::new(&pattern).map_err(|error| error.to_string())?;
        Ok(word == "true" || self.names.iter().any(|name| pattern.is_match(name)))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn commands_with_definitions() {
        let text = "// DEFINE: %{run} = tool \\\n// DEFINE:   %{opts} %s\n// DEFINE: %{opts} =\n\
                    // RUN: %{run} | check \\\n// RUN:   %(line) 100%%\n\
                    // REDEFINE: %{opts} = -v\n// RUN: %{run}\n// END.\n// RUN: never\n";
        // The later definition is replaced first, so `%{opts}` inside `%{run}` stays, as in lit.
        let script = Script::new(text).unwrap();
        let commands = script.commands(vec![("%s".to_owned(), "file".to_owned())]).unwrap();
        let texts: Vec<_> = commands.iter().map(|run| run.text.as_str()).collect();
        assert_eq!(texts, ["tool %{opts} file | check    5 100%", "tool %{opts} file"]);
    }

    #[test]
    fn conditions() {
        let names = ["system-linux".to_owned(), "target=x86_64-linux".to_owned()];
        let holds = |text| holds(text, &names);
        assert_eq!(holds("target=x86{{.*}} && !(asserts || system-aix)"), Ok(true));
        assert_eq!(holds("target={{(s390x|sparc.*)-.*}}"), Ok(false));
        assert!(holds("a b").is_err());
        assert!(holds("(a").is_err());
        let (deepest, too_deep) = ("!".repeat(100) + "yes", "!".repeat(101) + "yes");
        assert_eq!(holds(&deepest), Ok(false));
        assert!(holds(&too_deep).is_err());
    }
}
