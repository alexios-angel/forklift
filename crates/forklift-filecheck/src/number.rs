//! Numeric variables and expressions: `[[#%x,NAME: OTHER + 1]]`.
//!
//! Follows `llvm/lib/FileCheck/FileCheck.cpp` of LLVM 23.1.4.

use std::collections::{HashMap, HashSet};

use num_bigint::{BigInt, Sign};

use crate::text::{At, Output, Piece, Severity, Texts};

/// The most operands of one expression, so that a file can't exhaust the stack.
const MAX_OPERANDS: usize = 1000;
/// The most digits that a format can ask for.
const MAX_PRECISION: usize = 10_000;

/// Something that is wrong with a pattern or with a value for it.
#[derive(Clone)]
pub struct Problem {
    /// Where it is, if it has a place.
    pub range: Option<(At, At)>,
    pub message: String,
    /// LLVM prints an empty line after a problem with an expression.
    pub blank_after: bool,
}

pub type Result<T> = std::result::Result<T, Problem>;

/// How a number is written.
#[derive(Clone, Copy, PartialEq, Default)]
pub struct Format {
    kind: Kind,
    precision: usize,
    alternate: bool,
}

#[derive(Clone, Copy, PartialEq, Default)]
enum Kind {
    #[default]
    None,
    Unsigned,
    Signed,
    HexUpper,
    HexLower,
}

/// The variables that patterns set and use.
#[derive(Default)]
pub struct Variables<'a> {
    /// The values of string variables.
    pub strings: HashMap<&'a [u8], Piece<'a>>,
    /// The names of all string variables that a pattern defined so far.
    pub string_names: HashSet<&'a [u8]>,
    /// The numeric variables that have a name now.
    pub names: HashMap<&'a [u8], usize>,
    pub numbers: Vec<Number<'a>>,
    /// The number of `@LINE`.
    pub line: Option<usize>,
}

/// A numeric variable.
pub struct Number<'a> {
    pub format: Format,
    /// The line of the pattern that defined it.
    line: Option<usize>,
    pub value: Option<BigInt>,
    /// The text that the value came from.
    pub text: Option<Piece<'a>>,
}

/// An expression.
pub enum Expr<'a> {
    Value(BigInt),
    Variable { name: Piece<'a>, number: usize },
    Binary { text: Piece<'a>, op: Op, sides: Box<(Expr<'a>, Expr<'a>)> },
}

type Op = fn(BigInt, BigInt) -> Option<BigInt>;

/// Why an expression has no value.
pub enum Unknown<'a> {
    Overflow,
    Undefined(Piece<'a>),
}

/// What stands between `[[#` and `]]`.
pub struct Block<'a> {
    pub expr: Option<Expr<'a>>,
    pub format: Format,
    /// The variable that is set, with its name.
    pub defines: Option<(&'a [u8], usize)>,
}

/// What an operand may be.
#[derive(Clone, Copy, PartialEq)]
enum Allowed {
    LineVariable,
    /// The number after the operator of `[[@LINE+1]]`.
    LegacyLiteral,
    Any,
}

impl Problem {
    /// A problem with a piece of a text.
    pub fn new(piece: Piece<'_>, message: impl Into<String>) -> Self {
        let range = Some((piece.at, piece.end()));
        Self { range, message: message.into(), blank_after: false }
    }
    /// A problem that has no place.
    pub fn plain(message: impl Into<String>) -> Self {
        Self { range: None, message: message.into(), blank_after: false }
    }
    pub fn show(&self, texts: &Texts<'_>, out: &mut Output) {
        match self.range {
            Some((at, _)) => texts.show(out, at, Severity::Error, &self.message, None),
            None => out.print(format!("{}\n", self.message)),
        }
        if self.blank_after {
            out.print("\n");
        }
    }
}

fn fail<T>(piece: Piece<'_>, message: impl Into<String>) -> Result<T> {
    Err(Problem { blank_after: true, ..Problem::new(piece, message) })
}

impl Format {
    fn new(kind: Kind) -> Self {
        Self { kind, ..Self::default() }
    }
    fn is_hex(self) -> bool {
        matches!(self.kind, Kind::HexUpper | Kind::HexLower)
    }
    fn name(self) -> &'static str {
        match self.kind {
            Kind::None => "<none>",
            Kind::Unsigned => "%u",
            Kind::Signed => "%d",
            Kind::HexUpper => "%X",
            Kind::HexLower => "%x",
        }
    }
    /// The pattern for any number in this format.
    pub fn pattern(self) -> String {
        let prefix = if self.alternate { "0x" } else { "" };
        let sign = if self.kind == Kind::Signed { "-?" } else { "" };
        let (first, digits) = match self.kind {
            Kind::HexUpper => ("[1-9A-F]", "[0-9A-F]"),
            Kind::HexLower => ("[1-9a-f]", "[0-9a-f]"),
            _ => ("[1-9]", "[0-9]"),
        };
        if self.precision == 0 {
            return format!("{prefix}{sign}{digits}+");
        }
        format!("{prefix}{sign}({first}{digits}*)?{digits}{{{}}}", self.precision)
    }
    /// Writes a number in this format, if it can be written so.
    pub fn write(self, value: &BigInt) -> Option<String> {
        let negative = value.sign() == Sign::Minus;
        if negative && self.kind != Kind::Signed {
            return None;
        }
        let digits = value.magnitude().to_str_radix(if self.is_hex() { 16 } else { 10 });
        let digits = if self.kind == Kind::HexUpper { digits.to_uppercase() } else { digits };
        let sign = if negative { "-" } else { "" };
        let prefix = if self.alternate { "0x" } else { "" };
        Some(format!("{sign}{prefix}{digits:0>width$}", width = self.precision))
    }
    /// Reads a text that [`Self::pattern`] matched.
    pub fn read(self, text: &[u8]) -> Option<BigInt> {
        let text = if self.alternate { text.strip_prefix(b"0x")? } else { text };
        BigInt::parse_bytes(text, if self.is_hex() { 16 } else { 10 })
    }
}

impl<'a> Variables<'a> {
    fn add(&mut self, format: Format, line: Option<usize>) -> usize {
        self.numbers.push(Number { format, line, value: None, text: None });
        self.numbers.len() - 1
    }
    /// Makes `@LINE`.
    pub fn add_line(&mut self) {
        let number = self.add(Format::new(Kind::Unsigned), None);
        self.names.insert(b"@LINE", number);
        self.line = Some(number);
    }
    /// Forgets the variables whose names don't begin with `$`.
    pub fn clear_local(&mut self) {
        self.strings.retain(|name, _| name[0] == b'$');
        for (_, number) in self.names.extract_if(|name, _| name[0] != b'$') {
            self.numbers[number].value = None;
            self.numbers[number].text = None;
        }
    }
}

impl<'a> Expr<'a> {
    /// The value, or all the reasons why there is none.
    pub fn value(
        &self,
        variables: &Variables<'a>,
    ) -> std::result::Result<BigInt, Vec<Unknown<'a>>> {
        match self {
            Self::Value(value) => Ok(value.clone()),
            Self::Variable { name, number } => {
                variables.numbers[*number].value.clone().ok_or(vec![Unknown::Undefined(*name)])
            }
            Self::Binary { op, sides, .. } => {
                match (sides.0.value(variables), sides.1.value(variables)) {
                    (Ok(left), Ok(right)) => op(left, right).ok_or(vec![Unknown::Overflow]),
                    (Err(mut left), Err(right)) => {
                        left.extend(right);
                        Err(left)
                    }
                    (Err(problems), _) | (_, Err(problems)) => Err(problems),
                }
            }
        }
    }
    fn text(&self) -> String {
        match self {
            Self::Value(value) => value.to_string(),
            Self::Variable { name: text, .. } | Self::Binary { text, .. } => text.text(),
        }
    }
    /// The format of the variables in the expression.
    fn format(&self, variables: &Variables<'a>) -> Result<Format> {
        let (text, sides) = match self {
            Self::Value(_) => return Ok(Format::default()),
            Self::Variable { number, .. } => return Ok(variables.numbers[*number].format),
            Self::Binary { text, sides, .. } => (text, sides),
        };
        let left = sides.0.format(variables)?;
        let right = sides.1.format(variables)?;
        if left.kind == Kind::None {
            return Ok(right);
        }
        if right.kind != Kind::None && left != right {
            let message = format!(
                "implicit format conflict between '{}' ({}) and '{}' ({}), need an explicit \
                 format specifier",
                sides.0.text(),
                left.name(),
                sides.1.text(),
                right.name()
            );
            return fail(*text, message);
        }
        Ok(left)
    }
}

/// Reads the name of a variable. The result says whether it begins with `@`.
pub fn variable_name<'a>(text: &mut Piece<'a>) -> Result<(Piece<'a>, bool)> {
    let pseudo = text.starts_with("@");
    let start = usize::from(pseudo || text.starts_with("$"));
    if text.is_empty() {
        return fail(*text, "empty variable name");
    }
    let Some(first) = text.bytes.get(start) else {
        let kind = if pseudo { "pseudo" } else { "global" };
        return fail(text.skip(start), format!("empty {kind} variable name"));
    };
    if !first.is_ascii_alphabetic() && *first != b'_' {
        return fail(*text, "invalid variable name");
    }
    let letters = text.bytes[start..]
        .iter()
        .take_while(|byte| byte.is_ascii_alphanumeric() || **byte == b'_');
    let name = text.first(start + letters.count());
    *text = text.skip(name.bytes.len());
    Ok((name, pseudo))
}

/// Reads the digits of a number at the start of a text. Without a radix, a prefix such as `0x`
/// gives it.
pub fn integer(text: &mut Piece<'_>, radix: Option<u32>) -> Option<BigInt> {
    let (radix, prefix) = match (radix, text.bytes) {
        (Some(radix), _) => (radix, 0),
        (None, [b'0', b'x' | b'X', ..]) => (16, 2),
        (None, [b'0', b'b' | b'B', ..]) => (2, 2),
        (None, [b'0', b'o', ..]) => (8, 2),
        (None, [b'0', b'0'..=b'9', ..]) => (8, 1),
        (None, _) => (10, 0),
    };
    let rest = text.skip(prefix);
    let count = rest.bytes.iter().take_while(|byte| char::from(**byte).is_digit(radix)).count();
    let value = BigInt::parse_bytes(rest.first(count).bytes, radix)?;
    *text = rest.skip(count);
    Some(value)
}

/// Reads what stands between `[[#` and `]]`, or `[[@LINE+1]]` if it is legacy.
pub fn block<'a>(
    mut text: Piece<'a>,
    legacy: bool,
    line: Option<usize>,
    variables: &mut Variables<'a>,
) -> Result<Block<'a>> {
    // A comma also stands between the arguments of a function.
    let format_end = text.find(",").filter(|end| text.find("(").is_none_or(|paren| *end < paren));
    let mut format = Format::default();
    if let Some(end) = format_end {
        format = explicit_format(text.first(end))?;
        text = text.skip(end + 1);
    }
    let name = text.find(":").map(|end| text.first(end));
    if let Some(name) = name {
        text = text.skip(name.bytes.len() + 1);
    }
    text = text.trim_start();
    let constraint = text.eat("==");
    text = text.trim_start();
    if text.is_empty() && constraint {
        return fail(text, "empty numeric expression should not have a constraint");
    }
    let mut parser = Parser { variables, line, operands: 0 };
    let expr = match text.is_empty() {
        true => None,
        false => Some(parser.whole(text.trim_end(), legacy, constraint)?),
    };
    if format.kind == Kind::None {
        let implicit = expr.as_ref().map(|expr| expr.format(parser.variables)).transpose()?;
        let default = Format { kind: Kind::Unsigned, ..format };
        format = implicit.filter(|format| format.kind != Kind::None).unwrap_or(default);
    }
    let defines = name.map(|name| parser.definition(name.trim_start(), format)).transpose()?;
    Ok(Block { expr, format, defines })
}

fn explicit_format(text: Piece<'_>) -> Result<Format> {
    let mut text = text.trim_start().trim_end();
    if !text.eat("%") {
        return fail(text, "invalid matching format specification in expression");
    }
    let flag = text;
    let mut format = Format { alternate: text.eat("#"), ..Format::default() };
    if text.eat(".") {
        let precision = integer(&mut text, Some(10)).and_then(|value| usize::try_from(value).ok());
        let Some(precision) = precision.filter(|precision| *precision <= MAX_PRECISION) else {
            return fail(text, "invalid precision in format specifier");
        };
        format.precision = precision;
    }
    format.kind = match text.bytes.first() {
        None => Kind::None,
        Some(b'u') => Kind::Unsigned,
        Some(b'd') => Kind::Signed,
        Some(b'x') => Kind::HexLower,
        Some(b'X') => Kind::HexUpper,
        Some(_) => return fail(text, "invalid format specifier in expression"),
    };
    if format.alternate && !format.is_hex() {
        return fail(flag, "alternate form only supported for hex values");
    }
    let rest = text.skip(1).trim_start();
    if !rest.is_empty() {
        return fail(rest, "invalid matching format specification in expression");
    }
    Ok(format)
}

struct Parser<'p, 'a> {
    variables: &'p mut Variables<'a>,
    line: Option<usize>,
    operands: usize,
}

impl<'a> Parser<'_, 'a> {
    fn whole(&mut self, mut text: Piece<'a>, legacy: bool, constraint: bool) -> Result<Expr<'a>> {
        let all = text;
        let allowed = if legacy { Allowed::LineVariable } else { Allowed::Any };
        let mut expr = self.operand(&mut text, allowed, !constraint)?;
        while !text.is_empty() {
            expr = self.binary(all, &mut text, expr, legacy)?;
            if legacy && !text.is_empty() {
                let message =
                    format!("unexpected characters at end of expression '{}'", text.text());
                return fail(text, message);
            }
        }
        Ok(expr)
    }
    fn operand(
        &mut self,
        text: &mut Piece<'a>,
        allowed: Allowed,
        maybe_constraint: bool,
    ) -> Result<Expr<'a>> {
        self.operands += 1;
        if self.operands > MAX_OPERANDS {
            return fail(*text, "expression has too many operands");
        }
        if text.starts_with("(") {
            if allowed != Allowed::Any {
                return fail(*text, "parenthesized expression not permitted here");
            }
            return self.nested(text);
        }
        if allowed != Allowed::LegacyLiteral {
            match variable_name(text) {
                Ok((name, pseudo)) => return self.named(text, name, pseudo, allowed),
                Err(problem) if allowed == Allowed::LineVariable => return Err(problem),
                Err(_) => {}
            }
        }
        let start = *text;
        let negative = text.eat("-");
        let radix = (allowed == Allowed::LegacyLiteral).then_some(10);
        let Some(value) = integer(text, radix) else {
            let kind = if maybe_constraint { "matching constraint or " } else { "" };
            return fail(start, format!("invalid {kind}operand format"));
        };
        Ok(Expr::Value(if negative { -value } else { value }))
    }
    /// Reads the use of a variable or the call of a function, after its name.
    fn named(
        &mut self,
        text: &mut Piece<'a>,
        name: Piece<'a>,
        pseudo: bool,
        allowed: Allowed,
    ) -> Result<Expr<'a>> {
        if text.trim_start().starts_with("(") {
            if allowed != Allowed::Any {
                return fail(name, "unexpected function call");
            }
            return self.call(text, name);
        }
        if pseudo && name.bytes != b"@LINE" {
            return fail(name, format!("invalid pseudo numeric variable '{}'", name.text()));
        }
        // A variable that isn't defined is a problem only once a pattern needs its value.
        let known = self.variables.names.get(name.bytes).copied();
        let number = known.unwrap_or_else(|| {
            let number = self.variables.add(Format::new(Kind::Unsigned), None);
            self.variables.names.insert(name.bytes, number);
            number
        });
        if self.line.is_some() && self.variables.numbers[number].line == self.line {
            let message = format!(
                "numeric variable '{}' defined earlier in the same CHECK directive",
                name.text()
            );
            return fail(name, message);
        }
        Ok(Expr::Variable { name, number })
    }
    fn nested(&mut self, text: &mut Piece<'a>) -> Result<Expr<'a>> {
        *text = text.skip(1).trim_start();
        if text.is_empty() {
            return fail(*text, "missing operand in expression");
        }
        let mut expr = self.operand(text, Allowed::Any, false)?;
        *text = text.trim_start();
        while !text.is_empty() && !text.starts_with(")") {
            expr = self.binary(*text, text, expr, false)?;
            *text = text.trim_start();
        }
        if !text.eat(")") {
            return fail(*text, "missing ')' at end of nested expression");
        }
        Ok(expr)
    }
    /// Reads an operator and its right side. `all` is where the whole expression began.
    fn binary(
        &mut self,
        all: Piece<'a>,
        text: &mut Piece<'a>,
        left: Expr<'a>,
        legacy: bool,
    ) -> Result<Expr<'a>> {
        *text = text.trim_start();
        let Some(&operator) = text.bytes.first() else { return Ok(left) };
        let op: Op = match operator {
            b'+' => |left, right| Some(left + right),
            b'-' => |left, right| Some(left - right),
            _ => {
                let message = format!("unsupported operation '{}'", text.first(1).text());
                return fail(*text, message);
            }
        };
        *text = text.skip(1).trim_start();
        if text.is_empty() {
            return fail(*text, "missing operand in expression");
        }
        let allowed = if legacy { Allowed::LegacyLiteral } else { Allowed::Any };
        let right = self.operand(text, allowed, false)?;
        let text = all.first(text.at.offset - all.at.offset);
        Ok(Expr::Binary { text, op, sides: Box::new((left, right)) })
    }
    fn call(&mut self, text: &mut Piece<'a>, name: Piece<'a>) -> Result<Expr<'a>> {
        let op: Op = match name.bytes {
            b"add" => |left, right| Some(left + right),
            b"div" => |left, right| left.checked_div(&right),
            b"max" => |left, right| Some(left.max(right)),
            b"min" => |left, right| Some(left.min(right)),
            b"mul" => |left, right| Some(left * right),
            b"sub" => |left, right| Some(left - right),
            _ => return fail(name, format!("call to undefined function '{}'", name.text())),
        };
        *text = text.trim_start().skip(1).trim_start();
        let mut arguments = self.arguments(text)?;
        if !text.eat(")") {
            return fail(*text, "missing ')' at end of call expression");
        }
        let count = arguments.len();
        let (Some(right), Some(left), 2) = (arguments.pop(), arguments.pop(), count) else {
            let name_text = name.text();
            let message = format!("function '{name_text}' takes 2 arguments but {count} given");
            return fail(name, message);
        };
        Ok(Expr::Binary { text: *text, op, sides: Box::new((left, right)) })
    }
    fn arguments(&mut self, text: &mut Piece<'a>) -> Result<Vec<Expr<'a>>> {
        let mut arguments = Vec::new();
        while !text.is_empty() && !text.starts_with(")") {
            if text.starts_with(",") {
                return fail(*text, "missing argument");
            }
            arguments.push(self.argument(text)?);
            *text = text.trim_start();
            if !text.eat(",") {
                break;
            }
            *text = text.trim_start();
            if text.starts_with(")") {
                return fail(*text, "missing argument");
            }
        }
        Ok(arguments)
    }
    fn argument(&mut self, text: &mut Piece<'a>) -> Result<Expr<'a>> {
        let all = *text;
        let mut expr = self.operand(text, Allowed::Any, false)?;
        while !text.is_empty() {
            *text = text.trim_start();
            if text.starts_with(",") || text.starts_with(")") {
                break;
            }
            expr = self.binary(all, text, expr, false)?;
        }
        Ok(expr)
    }
    /// Reads the name of the variable that a block sets.
    fn definition(&mut self, mut text: Piece<'a>, format: Format) -> Result<(&'a [u8], usize)> {
        let (name, pseudo) = variable_name(&mut text)?;
        if pseudo {
            return fail(name, "definition of pseudo numeric variable unsupported");
        }
        if self.variables.string_names.contains(name.bytes) {
            let message = format!("string variable with name '{}' already exists", name.text());
            return fail(name, message);
        }
        let rest = text.trim_start();
        if !rest.is_empty() {
            return fail(rest, "unexpected characters after numeric variable name");
        }
        let Some(&number) = self.variables.names.get(name.bytes) else {
            return Ok((name.bytes, self.variables.add(format, self.line)));
        };
        if self.variables.numbers[number].format != format {
            return fail(rest, "format different from previous variable definition");
        }
        Ok((name.bytes, number))
    }
}
