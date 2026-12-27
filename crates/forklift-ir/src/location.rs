//! Places in source texts, and messages about them.

use std::fmt::Write as _;
use std::sync::Arc;

use crate::context::Context;
use crate::data::{Attr, AttrData, Location};

/// A source text that was given to a reader.
#[derive(PartialEq, Eq, Hash)]
pub struct Source {
    /// The file's name.
    pub name: String,
    /// The text.
    pub text: Arc<str>,
    /// Where each line begins.
    lines: Vec<u32>,
}

impl Source {
    pub(crate) fn new(name: &str, text: Arc<str>) -> Self {
        let ends = text.bytes().zip(1u32..).filter(|(byte, _)| *byte == b'\n').map(|(_, at)| at);
        let lines = std::iter::once(0).chain(ends).collect();
        Self { name: name.to_owned(), text, lines }
    }
    /// The line and column of a place, both counted from 1.
    #[must_use]
    pub fn line_and_column(&self, at: u32) -> (u32, u32) {
        let line = self.lines.partition_point(|&start| start <= at);
        (u32::try_from(line).unwrap_or(u32::MAX), at - self.lines[line - 1] + 1)
    }
    fn line(&self, number: u32) -> Option<&str> {
        self.text.lines().nth((number as usize).checked_sub(1)?)
    }
}

/// Where an operation came from, in eight bytes: a place in a source text, or an attribute.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct Loc {
    source: u32,
    at: u32,
}

const ATTRIBUTE: u32 = u32::MAX;
/// Marks a location that the reader will know when it has read the whole file.
const LATE: u32 = u32::MAX - 1;

impl Loc {
    /// `loc(unknown)`.
    pub const UNKNOWN: Self = Self { source: ATTRIBUTE, at: 4 };

    pub(crate) fn place(source: u32, at: usize) -> Self {
        Self { source, at: u32::try_from(at).expect("the reader refuses longer texts") }
    }
    pub(crate) fn new_late(number: usize) -> Self {
        Self { source: LATE, at: u32::try_from(number).expect("fewer than the text has bytes") }
    }
    pub(crate) fn late(self) -> Option<usize> {
        (self.source == LATE).then_some(self.at as usize)
    }
    /// The location that an attribute gives.
    #[must_use]
    pub fn attribute(attr: Attr) -> Self {
        Self { source: ATTRIBUTE, at: attr.row() }
    }
    /// The location as an attribute.
    #[must_use]
    pub fn to_attr(self, cx: &Context) -> Attr {
        if self.source == ATTRIBUTE {
            return Attr::of(self.at);
        }
        let source = cx.source(self.source);
        let start = source.line_and_column(self.at);
        let name = cx.str(&source.name);
        cx.attr(AttrData::Location(Location::File { name, start, end: start }))
    }
    /// The line in its file, counted from 1.
    #[must_use]
    pub fn line(self, cx: &Context) -> Option<u32> {
        file_place(cx, self.to_attr(cx)).map(|place| place.1)
    }
    /// Whether the location is `loc(unknown)`.
    #[must_use]
    pub fn is_unknown(self) -> bool {
        self == Self::UNKNOWN
    }
}

/// How bad what a message tells is.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Severity {
    /// The module or the request is wrong.
    Error,
    /// Something is likely to be wrong.
    Warning,
    /// Something that a pass has to say.
    Remark,
    /// More about the message before.
    Note,
}

/// A message about a place in a source.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Diagnostic {
    /// How bad it is.
    pub severity: Severity,
    /// The place.
    pub loc: Loc,
    /// What there is to say.
    pub message: String,
    /// More about it, about other places.
    pub notes: Vec<(Loc, String)>,
    /// Other messages that belong to the same failure.
    pub more: Vec<Diagnostic>,
}

/// What a check gives: nothing, or what is wrong. The box keeps the good case small.
pub type Checked<T = ()> = Result<T, Box<Diagnostic>>;

impl Diagnostic {
    /// An error.
    #[must_use]
    pub fn error(loc: Loc, message: impl Into<String>) -> Box<Self> {
        Self::new(Severity::Error, loc, message)
    }
    /// A message of any kind.
    #[must_use]
    pub fn new(severity: Severity, loc: Loc, message: impl Into<String>) -> Box<Self> {
        Box::new(Self {
            severity,
            loc,
            message: message.into(),
            notes: Vec::new(),
            more: Vec::new(),
        })
    }
    /// Adds a note about another place.
    #[must_use]
    pub fn note(mut self: Box<Self>, loc: Loc, message: impl Into<String>) -> Box<Self> {
        self.notes.push((loc, message.into()));
        self
    }
    /// Writes the message as compilers do: file, line and column, then the line of the source.
    #[must_use]
    pub fn render(&self, cx: &Context) -> String {
        let mut out = String::new();
        render_one(cx, &mut out, self.severity, self.loc, &self.message);
        for (loc, message) in &self.notes {
            render_one(cx, &mut out, Severity::Note, *loc, message);
        }
        out.extend(self.more.iter().map(|other| other.render(cx)));
        out
    }
}

/// The first place in a file that a location speaks of.
pub(crate) fn file_place(cx: &Context, attr: Attr) -> Option<(String, u32, u32)> {
    match cx.location(attr)? {
        Location::Unknown => None,
        Location::File { name, start, .. } => Some((cx.text(*name).to_owned(), start.0, start.1)),
        Location::Name { child, .. } => file_place(cx, *child),
        Location::CallSite { callee, caller } => {
            file_place(cx, *callee).or_else(|| file_place(cx, *caller))
        }
        Location::Fused { parts, .. } => parts.iter().find_map(|&part| file_place(cx, part)),
    }
}

fn render_one(cx: &Context, out: &mut String, severity: Severity, loc: Loc, message: &str) {
    let word = match severity {
        Severity::Error => "error",
        Severity::Warning => "warning",
        Severity::Remark => "remark",
        Severity::Note => "note",
    };
    let attr = loc.to_attr(cx);
    let Some((name, line, column)) = file_place(cx, attr) else {
        let _ = writeln!(out, "{}: {word}: {message}", cx.show_attr(attr));
        return;
    };
    let _ = writeln!(out, "{name}:{line}:{column}: {word}: {message}");
    let source = if loc.source == ATTRIBUTE {
        cx.sources().find(|source| source.name == name)
    } else {
        Some(cx.source(loc.source))
    };
    if let Some(text) = source.and_then(|source| source.line(line)) {
        // Tabs stay tabs, so that the mark stands under what it points at.
        let before = text.chars().take(column.saturating_sub(1) as usize);
        let space: String = before.map(|c| if c == '\t' { '\t' } else { ' ' }).collect();
        let _ = writeln!(out, "{text}\n{space}^");
    }
}
