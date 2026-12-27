//! Finding the directives in a check file.
//!
//! Follows `llvm/lib/FileCheck/FileCheck.cpp` of LLVM 23.1.4.

use std::collections::BTreeSet;
use std::rc::Rc;

use crate::Request;
use crate::number::{Problem, Result, Variables, integer};
use crate::pattern::{Kind, Pattern};
use crate::text::{Piece, is_blank};

/// A pattern with the prefix that it was found with.
pub struct Directive<'a> {
    pub pattern: Pattern<'a>,
    pub prefix: String,
}

/// A directive that moves forward in the text, with the `-DAG` and `-NOT` ones before it.
pub struct Check<'a> {
    pub main: Directive<'a>,
    pub before: Vec<Rc<Directive<'a>>>,
}

/// What follows a prefix.
enum Suffix {
    Comment,
    Pattern(Kind, usize, bool),
    BadNot,
    BadCount,
    Misspelled,
}

struct Reader<'r, 'a> {
    request: &'r Request,
    prefixes: Vec<&'r str>,
    comments: Vec<&'r str>,
    /// The prefixes that weren't found yet.
    missing: BTreeSet<&'r str>,
    variables: &'r mut Variables<'a>,
}

/// Reads all directives of a file. `implicit` holds the patterns of `-implicit-check-not`.
pub fn read<'a>(
    request: &Request,
    mut text: Piece<'a>,
    implicit: &[Piece<'a>],
    variables: &mut Variables<'a>,
) -> Result<Vec<Check<'a>>> {
    let (prefixes, comments) = (request.check_prefixes(), request.comment_prefixes());
    let missing = prefixes.iter().copied().collect();
    let mut reader = Reader { request, prefixes, comments, missing, variables };
    let implicit =
        implicit.iter().map(|text| reader.implicit(*text)).collect::<Result<Vec<_>>>()?;
    let mut before = implicit.clone();
    let mut checks: Vec<Check<'a>> = Vec::new();
    let mut line = 1;
    while let Some(directive) = reader.directive(&mut text, &mut line, checks.is_empty())? {
        if matches!(directive.pattern.kind, Kind::Dag | Kind::Not) {
            before.push(Rc::new(directive));
        } else {
            let before = std::mem::replace(&mut before, implicit.clone());
            checks.push(Check { main: directive, before });
        }
    }
    reader.validate_prefixes(!implicit.is_empty())?;
    if !before.is_empty() {
        let pattern = Pattern::end(text.at);
        let prefix = reader.prefixes[0].to_owned();
        checks.push(Check { main: Directive { pattern, prefix }, before });
    }
    Ok(checks)
}

impl Suffix {
    /// The kind, the count and whether the pattern is literal. `whole` begins at the prefix and
    /// `after` behind the suffix.
    fn kind(
        &self,
        whole: Piece<'_>,
        after: Piece<'_>,
        prefix: &str,
    ) -> Result<(Kind, usize, bool)> {
        let (place, message) = match self {
            Self::Pattern(kind, count, literal) => return Ok((*kind, *count, *literal)),
            Self::BadNot => (after, format!("unsupported -NOT combo on prefix '{prefix}'")),
            Self::BadCount => {
                (after, format!("invalid count in -COUNT specification on prefix '{prefix}'"))
            }
            Self::Misspelled | Self::Comment => {
                let directive = whole.first(after.at.offset - whole.at.offset).text();
                (whole, format!("misspelled directive '{directive}'"))
            }
        };
        Err(Problem::new(place, message))
    }
}

impl<'a> Directive<'a> {
    /// The name of the directive for messages.
    pub fn name(&self) -> String {
        let suffix = match self.pattern.kind {
            Kind::Plain if self.pattern.count > 1 => "-COUNT",
            Kind::Plain => "",
            Kind::Next => "-NEXT",
            Kind::Same => "-SAME",
            Kind::Not => "-NOT",
            Kind::Dag => "-DAG",
            Kind::Label => "-LABEL",
            Kind::Empty => "-EMPTY",
            Kind::End => return "implicit EOF".to_owned(),
        };
        let literal = if self.pattern.literal { "{LITERAL}" } else { "" };
        format!("{}{suffix}{literal}", self.prefix)
    }
    fn validate(&self, whole: Piece<'a>, first: bool) -> Result<()> {
        let prefix = &self.prefix;
        let suffix = match self.pattern.kind {
            Kind::Label if self.pattern.has_variable() => {
                let message = format!("found '{prefix}-LABEL:' with variable definition or use");
                return Err(Problem::new(whole, message));
            }
            Kind::Next if first => "NEXT",
            Kind::Same if first => "SAME",
            Kind::Empty if first => "EMPTY",
            _ => return Ok(()),
        };
        let message = format!("found '{prefix}-{suffix}' without previous '{prefix}: line");
        Err(Problem::new(whole, message))
    }
}

/// Whether a prefix right after this byte would be the end of another word.
fn is_word(byte: u8) -> bool {
    byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_')
}

impl<'r, 'a> Reader<'r, 'a> {
    fn implicit(&mut self, text: Piece<'a>) -> Result<Rc<Directive<'a>>> {
        let (prefix, kind) = ("IMPLICIT-CHECK", (Kind::Not, 1, false));
        let pattern = Pattern::new(kind, text, prefix, None, self.request, self.variables)?;
        Ok(Rc::new(Directive { pattern, prefix: prefix.to_owned() }))
    }
    /// Reads the next directive that isn't a comment. `text` moves behind it, and `line` is the
    /// number of the line where `text` begins.
    fn directive(
        &mut self,
        text: &mut Piece<'a>,
        line: &mut usize,
        first: bool,
    ) -> Result<Option<Directive<'a>>> {
        loop {
            let before = *text;
            let Some((whole, prefix, suffix)) = self.next(text) else { return Ok(None) };
            let skipped = before.first(whole.at.offset - before.at.offset);
            *line += skipped.bytes.iter().filter(|byte| **byte == b'\n').count();
            let content = self.content(*text);
            let after = std::mem::replace(text, text.from(content.end()));
            if matches!(suffix, Suffix::Comment) {
                continue;
            }
            self.missing.remove(prefix);
            let kind = suffix.kind(whole, after, prefix)?;
            let pattern =
                Pattern::new(kind, content, prefix, Some(*line), self.request, self.variables)?;
            let directive = Directive { pattern, prefix: prefix.to_owned() };
            directive.validate(whole, first)?;
            return Ok(Some(directive));
        }
    }
    /// The pattern at the start of a text: the rest of the line, without the blanks before it.
    fn content(&self, text: Piece<'a>) -> Piece<'a> {
        let length = text.bytes.iter().position(|byte| b"\n\r".contains(byte));
        let content = text.first(length.unwrap_or(text.bytes.len()));
        let exact = self.request.strict_whitespace && self.request.match_full_lines;
        if exact { content } else { content.trim_start() }
    }
    /// Finds the next prefix that a suffix follows. The result is the text from there on, the
    /// prefix and the suffix; `text` moves behind them. If there is none, `text` stays behind the
    /// last prefix that has no suffix, which is where LLVM says that the file ends.
    fn next(&self, text: &mut Piece<'a>) -> Option<(Piece<'a>, &'r str, Suffix)> {
        loop {
            let place = |prefix: &&'r str| Some((text.find(prefix)?, *prefix));
            let all = self.prefixes.iter().chain(&self.comments).filter_map(place);
            // Of two prefixes at the same place the longer one counts.
            let (at, prefix) = all.min_by_key(|(at, prefix)| (*at, usize::MAX - prefix.len()))?;
            let found = text.skip(at);
            let in_word = at > 0 && is_word(text.bytes[at - 1]);
            *text = found.skip(prefix.len());
            let mut after = *text;
            if !in_word && let Some(suffix) = self.suffix(&mut after, prefix) {
                *text = after;
                return Some((found, prefix, suffix));
            }
            *text = text.skip(text.bytes.iter().take_while(|byte| is_word(**byte)).count());
        }
    }
    /// Reads what stands between a prefix and the pattern.
    fn suffix(&self, text: &mut Piece<'a>, prefix: &str) -> Option<Suffix> {
        if self.comments.contains(&prefix) {
            return text.eat(":").then_some(Suffix::Comment);
        }
        if text.starts_with(":") || text.starts_with("{") {
            return modifiers(text, Kind::Plain, 1);
        }
        let misspelled = text.eat("_");
        if !misspelled && !text.eat("-") {
            return None;
        }
        let suffix = suffix_name(text)?;
        Some(if misspelled { Suffix::Misspelled } else { suffix })
    }
    fn validate_prefixes(&self, implicit: bool) -> Result<()> {
        let none = self.missing.len() == self.prefixes.len();
        let some = !self.request.allow_unused_prefixes && !self.missing.is_empty();
        if !none && !some || implicit && self.request.check_prefixes.is_empty() {
            return Ok(());
        }
        let names: Vec<_> = self.missing.iter().map(|name| format!("'{name}:'")).collect();
        let plural = if names.len() > 1 { "es" } else { "" };
        let names = names.join(", ");
        Err(Problem::plain(format!("error: no check strings found with prefix{plural} {names}")))
    }
}

/// Reads the name of a suffix, after its dash.
fn suffix_name(text: &mut Piece<'_>) -> Option<Suffix> {
    if text.eat("COUNT-") {
        let count = integer(text, Some(10)).and_then(|count| i32::try_from(count).ok());
        let ends = matches!(text.bytes.first(), Some(b':' | b'{'));
        return match count.and_then(|count| usize::try_from(count).ok()) {
            Some(count) if count > 0 && ends => modifiers(text, Kind::Plain, count),
            _ => Some(Suffix::BadCount),
        };
    }
    let bad = ["DAG", "NEXT", "SAME", "EMPTY"].iter().any(|name| {
        text.starts_with(&format!("{name}-NOT:")) || text.starts_with(&format!("NOT-{name}:"))
    });
    if bad {
        return Some(Suffix::BadNot);
    }
    let kinds = [
        ("NEXT", Kind::Next),
        ("SAME", Kind::Same),
        ("NOT", Kind::Not),
        ("DAG", Kind::Dag),
        ("LABEL", Kind::Label),
        ("EMPTY", Kind::Empty),
    ];
    let (_, kind) = kinds.into_iter().find(|(name, _)| text.eat(name))?;
    modifiers(text, kind, 1)
}

/// Reads the colon, and the modifiers before it if there are any.
fn modifiers(text: &mut Piece<'_>, kind: Kind, count: usize) -> Option<Suffix> {
    if text.eat(":") {
        return Some(Suffix::Pattern(kind, count, false));
    }
    if !text.eat("{") {
        return None;
    }
    let skip = |text: &mut Piece<'_>| {
        let space = |byte: &&u8| is_blank(**byte) || matches!(**byte, b'\n'..=b'\r');
        *text = text.skip(text.bytes.iter().take_while(space).count());
    };
    loop {
        skip(text);
        if !text.eat("LITERAL") {
            return None;
        }
        skip(text);
        if !text.eat(",") {
            break;
        }
    }
    text.eat("}:").then_some(Suffix::Pattern(kind, count, true))
}
