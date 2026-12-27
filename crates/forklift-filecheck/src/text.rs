//! Texts, places in them, and messages about them.

use std::fmt::Display;

/// A place in one of the texts.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct At {
    /// The number of the text in [`Texts`].
    pub text: usize,
    /// The number of bytes before the place.
    pub offset: usize,
}

/// A piece of one of the texts, which knows where it is.
#[derive(Clone, Copy)]
pub struct Piece<'a> {
    pub bytes: &'a [u8],
    pub at: At,
}

/// The texts that messages can point into, each with its name.
#[derive(Default)]
pub struct Texts<'a>(pub Vec<(String, &'a [u8])>);

/// How bad a message is.
#[derive(Clone, Copy)]
pub enum Severity {
    Error,
    Remark,
    Note,
}

/// The codes of a terminal, as LLVM writes them.
#[derive(Clone, Copy)]
pub enum Color {
    Bold,
    Red,
    Green,
    Blue,
    Magenta,
    Cyan,
    Black,
    Gray,
    OnCyan,
}

/// What the tool prints.
#[derive(Default)]
pub struct Output {
    /// The text so far.
    pub bytes: Vec<u8>,
    /// Whether to write the codes for colours.
    pub color: bool,
}

pub fn is_blank(byte: u8) -> bool {
    matches!(byte, b' ' | b'\t')
}

/// Where a text begins in another.
pub fn find(text: &[u8], wanted: &[u8]) -> Option<usize> {
    memchr::memmem::find(text, wanted)
}

impl<'a> Piece<'a> {
    pub fn is_empty(self) -> bool {
        self.bytes.is_empty()
    }
    pub fn skip(self, count: usize) -> Self {
        let count = count.min(self.bytes.len());
        let at = At { offset: self.at.offset + count, ..self.at };
        Self { bytes: &self.bytes[count..], at }
    }
    pub fn first(self, count: usize) -> Self {
        Self { bytes: &self.bytes[..count.min(self.bytes.len())], ..self }
    }
    /// What is left from a place in the piece on.
    pub fn from(self, at: At) -> Self {
        self.skip(at.offset - self.at.offset)
    }
    /// Skips a text if the piece begins with it.
    pub fn eat(&mut self, text: &str) -> bool {
        let found = self.bytes.starts_with(text.as_bytes());
        if found {
            *self = self.skip(text.len());
        }
        found
    }
    pub fn starts_with(self, text: &str) -> bool {
        self.bytes.starts_with(text.as_bytes())
    }
    pub fn find(self, text: &str) -> Option<usize> {
        find(self.bytes, text.as_bytes())
    }
    pub fn trim_start(self) -> Self {
        self.skip(self.bytes.iter().take_while(|byte| is_blank(**byte)).count())
    }
    pub fn trim_end(self) -> Self {
        let blanks = self.bytes.iter().rev().take_while(|byte| is_blank(**byte)).count();
        self.first(self.bytes.len() - blanks)
    }
    pub fn end(self) -> At {
        At { offset: self.at.offset + self.bytes.len(), ..self.at }
    }
    pub fn text(self) -> String {
        String::from_utf8_lossy(self.bytes).into_owned()
    }
}

impl<'a> Texts<'a> {
    /// Adds a text and gives all of it.
    pub fn add(&mut self, name: impl Into<String>, bytes: &'a [u8]) -> Piece<'a> {
        self.0.push((name.into(), bytes));
        Piece { bytes, at: At { text: self.0.len() - 1, offset: 0 } }
    }
    /// The line and the column of a place, counted from 1.
    pub fn line_and_column(&self, at: At) -> (usize, usize) {
        let before = &self.0[at.text].1[..at.offset];
        let line = before.iter().filter(|byte| **byte == b'\n').count() + 1;
        let start = before.iter().rposition(|byte| b"\n\r".contains(byte));
        (line, at.offset - start.map_or(0, |start| start + 1) + 1)
    }
    /// Prints a message with the line that it is about.
    pub fn show(
        &self,
        out: &mut Output,
        at: At,
        severity: Severity,
        message: impl Display,
        range: Option<(At, At)>,
    ) {
        let (name, bytes) = &self.0[at.text];
        let (line, column) = self.line_and_column(at);
        out.colored(Color::Bold, format!("{name}:{line}:{column}: "));
        let (kind, color) = match severity {
            Severity::Error => ("error: ", Color::Red),
            Severity::Remark => ("remark: ", Color::Blue),
            Severity::Note => ("note: ", Color::Black),
        };
        out.colored(color, kind);
        out.colored(Color::Bold, format!("{message}\n"));
        let start = at.offset + 1 - column;
        let length = bytes[start..].iter().position(|byte| b"\n\r".contains(byte));
        let content = &bytes[start..length.map_or(bytes.len(), |length| start + length)];
        out.bytes.extend(with_tabs(content, content));
        out.bytes.push(b'\n');
        if !content.is_ascii() {
            return;
        }
        let range = range.map(|(from, to)| (from.offset.max(start) - start, to.offset - start));
        let marks = marks(content.len(), column - 1, range);
        let mut marks = String::from_utf8_lossy(&with_tabs(&marks, content)).into_owned();
        marks.push('\n');
        out.colored(Color::Green, marks);
    }
}

/// The line below a line of source: a caret, and a tilde below the rest of a range.
fn marks(length: usize, column: usize, range: Option<(usize, usize)>) -> Vec<u8> {
    let mut marks = vec![b' '; length + 1];
    if let Some((from, to)) = range {
        marks[from.min(length)..to.min(length)].fill(b'~');
    }
    marks[column.min(length)] = b'^';
    marks.truncate(marks.iter().rposition(|mark| *mark != b' ').map_or(0, |last| last + 1));
    marks
}

/// Widens each byte that stands at a tab of the source line up to the next multiple of 8.
fn with_tabs(bytes: &[u8], line: &[u8]) -> Vec<u8> {
    let mut wide = Vec::with_capacity(bytes.len());
    for (at, byte) in bytes.iter().enumerate() {
        let tab = line.get(at) == Some(&b'\t');
        let shown = if *byte == b'\t' { b' ' } else { *byte };
        wide.push(shown);
        while tab && wide.len() % 8 != 0 {
            wide.push(shown);
        }
    }
    wide
}

impl Color {
    fn code(self) -> &'static str {
        match self {
            Self::Bold => "\x1b[1m",
            Self::Red => "\x1b[0;1;31m",
            Self::Green => "\x1b[0;1;32m",
            Self::Blue => "\x1b[0;1;34m",
            Self::Magenta => "\x1b[0;1;35m",
            Self::Cyan => "\x1b[0;1;36m",
            Self::Black => "\x1b[0;1;30m",
            Self::Gray => "\x1b[0;1;90m",
            Self::OnCyan => "\x1b[0;1;46m",
        }
    }
}

impl Output {
    pub(crate) fn print(&mut self, text: impl Display) {
        self.bytes.extend(text.to_string().bytes());
    }
    pub(crate) fn start(&mut self, color: Color) {
        if self.color {
            self.print(color.code());
        }
    }
    pub(crate) fn reset(&mut self) {
        if self.color {
            self.print("\x1b[0m");
        }
    }
    pub(crate) fn colored(&mut self, color: Color, text: impl Display) {
        self.start(color);
        self.print(text);
        self.reset();
    }
}
