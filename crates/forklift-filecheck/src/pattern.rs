//! What stands after `CHECK:`, and finding it in a text.
//!
//! Follows `llvm/lib/FileCheck/FileCheck.cpp` of LLVM 23.1.4.

use std::collections::BTreeMap;

use crate::Request;
use crate::number::{self, Expr, Format, Problem, Result, Unknown, Variables, variable_name};
use crate::regex::{Flags, Groups, Regex, escape};
use crate::text::{At, Piece, find, is_blank};

/// The last group that a back-reference can name.
const MAX_REFERENCE: usize = 20;

/// The kinds of directives that look for something.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Plain,
    Next,
    Same,
    Not,
    Dag,
    Label,
    Empty,
    /// The end of the text, which stands after the last `-NOT` or `-DAG`.
    End,
}

/// One pattern.
pub struct Pattern<'a> {
    pub kind: Kind,
    /// How often it must be found.
    pub count: usize,
    /// Whether it has the modifier `{LITERAL}`.
    pub literal: bool,
    pub at: At,
    line: Option<usize>,
    fixed: &'a [u8],
    regex: Vec<u8>,
    /// The regular expression, if it is the same each time.
    compiled: Option<Regex>,
    ignore_case: bool,
    substitutions: Vec<Substitution<'a>>,
    strings: BTreeMap<&'a [u8], usize>,
    /// For each numeric variable that is set, its number and its group.
    numbers: BTreeMap<&'a [u8], (usize, usize)>,
}

/// A value that is put into the regular expression before it is used.
struct Substitution<'a> {
    /// Where in the regular expression it goes.
    offset: usize,
    from: Piece<'a>,
    /// The numeric expression; without one it is a string variable.
    expr: Option<(Expr<'a>, Format)>,
}

/// Why a pattern wasn't found.
pub enum Miss {
    NotFound,
    /// The pattern has no meaning, for example since a variable isn't set.
    Invalid(Vec<Problem>),
}

/// Where a pattern was found.
#[derive(Clone, Copy)]
pub struct Found {
    pub start: usize,
    pub length: usize,
}

impl<'a> Pattern<'a> {
    /// The end of a text as a pattern.
    pub fn end(at: At) -> Self {
        Self {
            kind: Kind::End,
            count: 1,
            literal: false,
            at,
            line: None,
            fixed: &[],
            regex: Vec::new(),
            compiled: None,
            ignore_case: false,
            substitutions: Vec::new(),
            strings: BTreeMap::new(),
            numbers: BTreeMap::new(),
        }
    }
    /// Reads a pattern of the given kind.
    pub fn new(
        (kind, count, literal): (Kind, usize, bool),
        text: Piece<'a>,
        prefix: &str,
        line: Option<usize>,
        request: &Request,
        variables: &mut Variables<'a>,
    ) -> Result<Self> {
        let ignore_case = request.ignore_case;
        let mut pattern = Self { kind, count, literal, line, ignore_case, ..Self::end(text.at) };
        let exact = request.strict_whitespace && request.match_full_lines;
        let text = if exact { text } else { text.trim_end() };
        if text.is_empty() != (kind == Kind::Empty) {
            let message = if text.is_empty() {
                format!("found empty check string with prefix '{prefix}:'")
            } else {
                format!("found non-empty check string for empty check with prefix '{prefix}:'")
            };
            return Err(Problem::new(text, message));
        }
        let full_line = request.match_full_lines && kind != Kind::Not;
        let plain = !full_line && text.find("{{").is_none() && text.find("[[").is_none();
        if kind == Kind::Empty {
            pattern.regex = b"(\n$)".to_vec();
        } else if literal || plain {
            pattern.fixed = text.bytes;
            return Ok(pattern);
        } else {
            let blanks: &[u8] = if request.strict_whitespace { b"" } else { b" *" };
            let mut builder = Builder { pattern: &mut pattern, variables, group: 1 };
            if full_line {
                builder.pattern.regex = [b"^", blanks].concat();
            }
            builder.all(text)?;
            if full_line {
                pattern.regex.extend([blanks, b"$"].concat());
            }
        }
        if pattern.substitutions.is_empty() {
            pattern.compiled = Regex::new(&pattern.regex, by_line(ignore_case)).ok();
        }
        Ok(pattern)
    }
    /// Whether it sets or uses a variable, apart from setting numeric ones.
    pub fn has_variable(&self) -> bool {
        !self.substitutions.is_empty() || !self.strings.is_empty()
    }
    /// Finds the pattern and sets its variables.
    pub fn find(
        &self,
        text: Piece<'a>,
        variables: &mut Variables<'a>,
    ) -> std::result::Result<Found, Miss> {
        if self.kind == Kind::End {
            return Ok(Found { start: text.bytes.len(), length: 0 });
        }
        if !self.fixed.is_empty() {
            let start = if self.ignore_case {
                find(&text.bytes.to_ascii_lowercase(), &self.fixed.to_ascii_lowercase())
            } else {
                find(text.bytes, self.fixed)
            };
            let start = start.ok_or(Miss::NotFound)?;
            return Ok(Found { start, length: self.fixed.len() });
        }
        let filled;
        let regex = if self.substitutions.is_empty() {
            self.compiled.as_ref()
        } else {
            let pattern = self.fill(variables).map_err(Miss::Invalid)?;
            filled = Regex::new(&pattern, by_line(self.ignore_case));
            filled.as_ref().ok()
        };
        let groups = regex.and_then(|regex| regex.find(text.bytes)).ok_or(Miss::NotFound)?;
        self.set_variables(text, &groups, variables);
        // The pattern of an empty line begins with the newline before it.
        let skip = usize::from(self.kind == Kind::Empty);
        let whole = groups[0].clone().unwrap_or(0..0);
        Ok(Found { start: whole.start + skip, length: whole.len() - skip })
    }
    fn set_variables(&self, text: Piece<'a>, groups: &Groups, variables: &mut Variables<'a>) {
        let group = |number: usize| {
            let at = groups[number].clone().unwrap_or(0..0);
            text.skip(at.start).first(at.len())
        };
        for (name, number) in &self.strings {
            variables.strings.insert(name, group(*number));
        }
        for (name, (variable, number)) in &self.numbers {
            variables.names.entry(name).or_insert(*variable);
            let variable = &mut variables.numbers[*variable];
            variable.value = variable.format.read(group(*number).bytes);
            variable.text = Some(group(*number));
        }
    }
    /// Puts the values of variables and expressions into the regular expression.
    fn fill(&self, variables: &mut Variables<'a>) -> std::result::Result<Vec<u8>, Vec<Problem>> {
        self.set_line(variables);
        let mut regex = Vec::new();
        let mut problems = Vec::new();
        let mut done = 0;
        for substitution in &self.substitutions {
            regex.extend(&self.regex[done..substitution.offset]);
            done = substitution.offset;
            match substitution.value(variables) {
                Ok(value) if substitution.expr.is_some() => regex.extend(value),
                Ok(value) => regex.extend(escape(&value)),
                Err(more) => problems.extend(more),
            }
        }
        regex.extend(&self.regex[done..]);
        if problems.is_empty() { Ok(regex) } else { Err(problems) }
    }
    fn set_line(&self, variables: &mut Variables<'a>) {
        if let (Some(line), Some(number)) = (self.line, variables.line) {
            variables.numbers[number].value = Some(line.into());
        }
    }
    /// Says which values were put into the pattern.
    pub fn substitution_notes(&self, variables: &Variables<'a>) -> Vec<String> {
        let note = |substitution: &Substitution<'a>| {
            let value = substitution.value(variables).ok()?;
            let odd = |byte: &u8| !matches!(byte, b' '..=b'~') || *byte == b'"';
            let escaped = substitution.expr.is_none() && value.iter().any(odd);
            let shown = if escaped { escape_text(&value) } else { lossy(&value) };
            let end = if escaped { " (escaped value)" } else { "" };
            let from = escape_text(substitution.from.bytes);
            Some(format!("with \"{from}\" equal to \"{shown}\"{end}"))
        };
        self.substitutions.iter().filter_map(note).collect()
    }
    /// Says which variables the pattern would have set.
    pub fn attempt_note(&self) -> Option<String> {
        let names: Vec<_> = (self.strings.keys().chain(self.numbers.keys()))
            .map(|name| format!("\"{}\"", lossy(name)))
            .collect();
        let names = names.join(", ");
        (!names.is_empty()).then(|| format!("pattern attempts to capture variables: {names}"))
    }
    /// The variables that the pattern set, each with its value, in the order of the text.
    pub fn captures(&self, variables: &Variables<'a>) -> Vec<(String, Piece<'a>)> {
        let strings = self.strings.keys().map(|name| (name, variables.strings.get(name).copied()));
        let numbers =
            self.numbers.iter().map(|(name, (number, _))| (name, variables.numbers[*number].text));
        let mut all: Vec<_> = strings
            .chain(numbers)
            .filter_map(|(name, value)| Some((lossy(name), value?)))
            .collect();
        all.sort_by_key(|(_, value)| value.at);
        all
    }
    /// Guesses which place in the text the pattern was meant for.
    pub fn likely_place(&self, text: Piece<'a>) -> Option<At> {
        const LIMIT: usize = 4096;
        let example = if self.fixed.is_empty() { &self.regex } else { self.fixed };
        let limit = text.bytes.len().min(LIMIT);
        if limit * example.len() > LIMIT * 2048 {
            return None;
        }
        let mut lines = 0;
        let mut best: Option<(f64, usize)> = None;
        for (at, byte) in text.bytes[..limit].iter().enumerate() {
            lines += u32::from(*byte == b'\n');
            if is_blank(*byte) {
                continue;
            }
            let part = text.skip(at).first(example.len()).bytes;
            let line = part.split(|byte| *byte == b'\n').next().unwrap_or(part);
            let distance = edit_distance(line, example);
            let quality = f64::from(distance) + f64::from(lines) / 100.0;
            if best.is_none_or(|(best, _)| quality < best) {
                best = Some((quality, at));
            }
        }
        let (quality, at) = best?;
        (at > 0 && quality < 50.0).then(|| text.skip(at).at)
    }
}

impl<'a> Substitution<'a> {
    fn value(&self, variables: &Variables<'a>) -> std::result::Result<Vec<u8>, Vec<Problem>> {
        let undefined =
            |name: Piece<'a>| Problem::new(name, format!("undefined variable: {}", name.text()));
        let Some((expr, format)) = &self.expr else {
            let value = variables.strings.get(self.from.bytes);
            return value.map(|value| value.bytes.to_vec()).ok_or(vec![undefined(self.from)]);
        };
        let overflow = || {
            let message = "unable to substitute variable or numeric expression: overflow error";
            Problem::new(self.from, message)
        };
        let problem = |unknown| match unknown {
            Unknown::Overflow => overflow(),
            Unknown::Undefined(name) => undefined(name),
        };
        let value = expr.value(variables);
        let value = value.map_err(|all| all.into_iter().map(problem).collect::<Vec<_>>())?;
        format.write(&value).map(String::into_bytes).ok_or_else(|| vec![overflow()])
    }
}

fn by_line(ignore_case: bool) -> Flags {
    Flags { ignore_case, by_line: true }
}

fn lossy(text: &[u8]) -> String {
    String::from_utf8_lossy(text).into_owned()
}

/// Escapes a text as in C, with three octal digits for what has no name.
fn escape_text(text: &[u8]) -> String {
    let escape = |byte: &u8| match byte {
        b'\\' => "\\\\".to_owned(),
        b'\t' => "\\t".to_owned(),
        b'\n' => "\\n".to_owned(),
        b'"' => "\\\"".to_owned(),
        b' '..=b'~' => char::from(*byte).to_string(),
        _ => format!("\\{byte:03o}"),
    };
    text.iter().map(escape).collect()
}

/// How many bytes must be added, removed or replaced to turn one text into the other.
fn edit_distance(from: &[u8], to: &[u8]) -> u32 {
    let mut row: Vec<u32> = (0..).take(to.len() + 1).collect();
    for byte in from {
        let mut corner = row[0];
        row[0] += 1;
        for (at, other) in to.iter().enumerate() {
            let replaced = corner + u32::from(byte != other);
            corner = row[at + 1];
            row[at + 1] = replaced.min(row[at] + 1).min(corner + 1);
        }
    }
    row[to.len()]
}

/// Turns the text of a pattern into a regular expression.
struct Builder<'p, 'a> {
    pattern: &'p mut Pattern<'a>,
    variables: &'p mut Variables<'a>,
    /// The number of the next group.
    group: usize,
}

impl<'a> Builder<'_, 'a> {
    fn all(&mut self, mut text: Piece<'a>) -> Result<()> {
        while !text.is_empty() {
            text = if text.starts_with("{{") {
                self.regex(text)?
            } else if text.starts_with("[[") && !text.starts_with("[[[") {
                self.block(text)?
            } else {
                let next = |mark| text.skip(1).find(mark).map(|at| at + 1);
                let end = next("{{").into_iter().chain(next("[[")).min();
                let fixed = text.first(end.unwrap_or(text.bytes.len()));
                self.pattern.regex.extend(escape(fixed.bytes));
                text.skip(fixed.bytes.len())
            };
        }
        Ok(())
    }
    /// Reads `{{...}}`.
    fn regex(&mut self, text: Piece<'a>) -> Result<Piece<'a>> {
        let Some(end) = text.find("}}") else {
            return Err(Problem::new(text, "found start of regex string with no end '}}'"));
        };
        // `abc{{x|z}}def` means `abc(x|z)def`.
        let grouped = text.find("|").is_some();
        if grouped {
            self.pattern.regex.push(b'(');
            self.group += 1;
        }
        self.add(text.skip(2).first(end.saturating_sub(2)))?;
        if grouped {
            self.pattern.regex.push(b')');
        }
        Ok(text.skip(end + 2))
    }
    /// Adds a regular expression from the file.
    fn add(&mut self, regex: Piece<'a>) -> Result<()> {
        let compiled = Regex::new(regex.bytes, by_line(false))
            .map_err(|error| Problem::new(regex, format!("invalid regex: {error}")))?;
        self.group += compiled.groups();
        self.pattern.regex.extend(regex.bytes);
        Ok(())
    }
    /// Reads `[[...]]`.
    fn block(&mut self, text: Piece<'a>) -> Result<Piece<'a>> {
        let inner = text.skip(2);
        let Some(end) = block_end(inner)? else {
            return Err(Problem::new(text, "Invalid substitution block, no ]] found"));
        };
        let mut block = inner.first(end);
        if block.eat("#") {
            self.number(block, false)?;
        } else if block.starts_with("@") && block.find(":").is_none() {
            no_blanks(block)?;
            let mut name = block;
            variable_name(&mut name)?;
            self.number(block, true)?;
        } else {
            self.string(block)?;
        }
        Ok(inner.skip(end + 2))
    }
    /// Reads `[[NAME]]` or `[[NAME:regex]]`.
    fn string(&mut self, block: Piece<'a>) -> Result<()> {
        no_blanks(block.first(block.find(":").unwrap_or(block.bytes.len())))?;
        let mut rest = block;
        let (name, pseudo) = variable_name(&mut rest)?;
        if block.find(":").is_none() {
            if !rest.is_empty() {
                return Err(Problem::new(name, "invalid name in string variable use"));
            }
            return self.use_string(name);
        }
        if pseudo || !rest.eat(":") {
            return Err(Problem::new(name, "invalid name in string variable definition"));
        }
        if self.variables.names.contains_key(name.bytes) {
            let message = format!("numeric variable with name '{}' already exists", name.text());
            return Err(Problem::new(name, message));
        }
        self.pattern.strings.insert(name.bytes, self.group);
        self.variables.string_names.insert(name.bytes);
        self.group += 1;
        self.pattern.regex.push(b'(');
        if !rest.is_empty() {
            self.add(rest)?;
        }
        self.pattern.regex.push(b')');
        Ok(())
    }
    fn use_string(&mut self, name: Piece<'a>) -> Result<()> {
        // A variable that this pattern sets is only known while it is matched.
        let Some(&group) = self.pattern.strings.get(name.bytes) else {
            let offset = self.pattern.regex.len();
            self.pattern.substitutions.push(Substitution { offset, from: name, expr: None });
            return Ok(());
        };
        let reference = match group {
            1..=9 => format!("\\{group}"),
            10..=MAX_REFERENCE => format!("\\g{{{group}}}"),
            _ => {
                let message = format!("Can't back-reference more than {MAX_REFERENCE} variables");
                return Err(Problem::new(name, message));
            }
        };
        self.pattern.regex.extend(reference.bytes());
        Ok(())
    }
    /// Reads `[[#...]]` after the `#`, or `[[@LINE...]]`.
    fn number(&mut self, text: Piece<'a>, legacy: bool) -> Result<()> {
        let line = self.pattern.line;
        let block = number::block(text, legacy, line, self.variables)?;
        if let Some((name, number)) = block.defines {
            self.pattern.regex.push(b'(');
            self.pattern.numbers.insert(name, (number, self.group));
            self.variables.names.insert(name, number);
            self.group += 1;
        }
        if let Some(expr) = block.expr {
            let offset = self.pattern.regex.len();
            let expr = Some((expr, block.format));
            self.pattern.substitutions.push(Substitution { offset, from: text, expr });
        } else {
            let any = block.format.pattern();
            self.group += any.matches('(').count();
            self.pattern.regex.extend(any.bytes());
        }
        if block.defines.is_some() {
            self.pattern.regex.push(b')');
        }
        Ok(())
    }
}

fn no_blanks(name: Piece<'_>) -> Result<()> {
    match name.bytes.iter().position(|byte| is_blank(*byte)) {
        Some(at) => Err(Problem::new(name.skip(at), "unexpected whitespace")),
        None => Ok(()),
    }
}

/// Finds the `]]` that closes a block, past the brackets of regular expressions in it.
fn block_end(text: Piece<'_>) -> Result<Option<usize>> {
    let mut depth = 0;
    let mut at = 0;
    while let Some(byte) = text.bytes.get(at) {
        match byte {
            b']' if depth == 0 && text.skip(at).starts_with("]]") => return Ok(Some(at)),
            b']' if depth == 0 => {
                let message = "missing closing \"]\" for regex variable";
                return Err(Problem::new(text.skip(at), message));
            }
            b']' => depth -= 1,
            b'[' => depth += 1,
            // The next byte stands for itself.
            b'\\' => at += 1,
            _ => {}
        }
        at += 1;
    }
    Ok(None)
}
