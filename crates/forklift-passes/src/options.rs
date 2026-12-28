//! The options of passes and their text form, as in `canonicalize{top-down=false}`.
//!
//! The rules follow `mlir/lib/Pass/PassRegistry.cpp` and `mlir/include/mlir/Pass/PassOptions.h` of
//! LLVM 23.1.4.

use std::sync::Arc;

use crate::pipeline::{Pipeline, Registry};

/// What an option can be set to.
#[derive(Clone, Debug)]
pub enum Kind {
    /// `true` or `false`. The name alone means `true`.
    Flag,
    /// A whole number.
    Int,
    /// A whole number that isn't negative.
    Count,
    /// Any text.
    Text,
    /// One of a few words.
    Choice(&'static [&'static str]),
    /// Any number of others, with commas between them. An option that is given again adds to it.
    List(Box<Kind>),
    /// Options in braces.
    Nested(Arc<[OptionDef]>),
    /// A pipeline with the kind of operation that it is for, as in `func.func(cse)`.
    Pipeline,
}

/// What an option is set to.
#[derive(Clone, Debug, PartialEq)]
pub enum Value {
    /// For [`Kind::Flag`].
    Flag(bool),
    /// For [`Kind::Int`] and [`Kind::Count`].
    Int(i64),
    /// For [`Kind::Text`] and [`Kind::Choice`].
    Text(String),
    /// For [`Kind::List`].
    List(Vec<Value>),
    /// For [`Kind::Nested`].
    Nested(Options),
    /// For [`Kind::Pipeline`].
    Pipeline(Pipeline),
}

impl From<bool> for Value {
    fn from(flag: bool) -> Self {
        Self::Flag(flag)
    }
}
impl From<i64> for Value {
    fn from(number: i64) -> Self {
        Self::Int(number)
    }
}
impl From<&str> for Value {
    fn from(text: &str) -> Self {
        Self::Text(text.to_owned())
    }
}

/// An option that a pass has.
#[derive(Clone, Debug)]
pub struct OptionDef {
    /// Its name.
    pub name: &'static str,
    /// What it is for, in one line.
    pub summary: &'static str,
    /// What it can be set to.
    pub kind: Kind,
    /// What it is if it isn't set.
    pub default: Value,
}

impl OptionDef {
    /// An option that isn't a list.
    #[must_use]
    pub fn new(
        name: &'static str,
        kind: Kind,
        default: impl Into<Value>,
        summary: &'static str,
    ) -> Self {
        Self { name, summary, kind, default: default.into() }
    }
    /// A list, which is empty if it isn't set.
    #[must_use]
    pub fn list(name: &'static str, of: Kind, summary: &'static str) -> Self {
        let default = Value::List(Vec::new());
        Self { name, summary, kind: Kind::List(Box::new(of)), default }
    }
}

/// What all options of a pass are set to.
#[derive(Clone, Debug)]
pub struct Options {
    defs: Arc<[OptionDef]>,
    values: Vec<Value>,
}

impl PartialEq for Options {
    fn eq(&self, other: &Self) -> bool {
        self.values == other.values
    }
}

impl Options {
    /// Every option as it is if it isn't set.
    #[must_use]
    pub fn new(defs: &Arc<[OptionDef]>) -> Self {
        let values = defs.iter().map(|def| def.default.clone()).collect();
        Self { defs: defs.clone(), values }
    }
    /// Sets the options that a text gives, such as `max-iterations=1 top-down`.
    ///
    /// # Errors
    /// What is wrong with the text.
    pub fn parse(&mut self, mut text: &str, registry: &Registry) -> Result<(), String> {
        while !text.is_empty() {
            let (name, value) = next_option(&mut text);
            if name.is_empty() {
                continue;
            }
            let Some(at) = self.defs.iter().position(|def| def.name == name) else {
                return Err(format!("<Pass-Options-Parser>: no such option {name}"));
            };
            let def = &self.defs[at];
            let told = |problem| format!("for the --{name} option: {problem}");
            let new = parse_value(&def.kind, value, registry).map_err(told)?;
            // The first values for a list replace what it was before, the others are added.
            match (&mut self.values[at], new) {
                (Value::List(all), Value::List(more))
                    if Value::List(all.clone()) != def.default =>
                {
                    all.extend(more);
                }
                (old, new) => *old = new,
            }
        }
        Ok(())
    }
    /// The options in braces, sorted by name, or nothing if there are none.
    #[must_use]
    pub fn show(&self) -> String {
        if self.defs.is_empty() {
            return String::new();
        }
        let mut all: Vec<_> = self.defs.iter().zip(&self.values).collect();
        all.sort_by_key(|(def, _)| def.name);
        let shown = all.into_iter().map(|(def, value)| match value {
            Value::List(_) if *value == def.default => String::new(),
            Value::List(_) => format!("{}={{{}}}", def.name, show_value(value)),
            _ => format!("{}={}", def.name, show_value(value)),
        });
        format!("{{{}}}", shown.collect::<Vec<_>>().join(" "))
    }
    /// What an option is set to.
    ///
    /// # Panics
    /// If the pass has no such option.
    #[must_use]
    pub fn value(&self, name: &str) -> &Value {
        let at = self.defs.iter().position(|def| def.name == name);
        &self.values[at.unwrap_or_else(|| panic!("the pass has no option '{name}'"))]
    }
    /// Sets an option.
    ///
    /// # Panics
    /// If the pass has no such option.
    pub fn set(&mut self, name: &str, value: impl Into<Value>) {
        let at = self.defs.iter().position(|def| def.name == name);
        self.values[at.unwrap_or_else(|| panic!("the pass has no option '{name}'"))] = value.into();
    }
    /// Whether a flag is set.
    #[must_use]
    pub fn flag(&self, name: &str) -> bool {
        matches!(self.value(name), Value::Flag(true))
    }
    /// The number that an option is set to.
    #[must_use]
    pub fn int(&self, name: &str) -> i64 {
        if let Value::Int(number) = self.value(name) { *number } else { 0 }
    }
    /// The number that an option is set to, where a negative one stands for no limit.
    #[must_use]
    pub fn limit(&self, name: &str) -> Option<usize> {
        usize::try_from(self.int(name)).ok()
    }
    /// The text or the word that an option is set to.
    #[must_use]
    pub fn text(&self, name: &str) -> &str {
        if let Value::Text(text) = self.value(name) { text } else { "" }
    }
    /// The values of a list.
    #[must_use]
    pub fn list(&self, name: &str) -> &[Value] {
        if let Value::List(all) = self.value(name) { all } else { &[] }
    }
    /// The texts of a list.
    #[must_use]
    pub fn texts(&self, name: &str) -> Vec<String> {
        self.list(name).iter().map(show_value).collect()
    }
}

fn show_value(value: &Value) -> String {
    match value {
        Value::Flag(flag) => flag.to_string(),
        Value::Int(number) => number.to_string(),
        Value::Text(text) => {
            // A blank would end the value, unless there is a brace or a quote before it.
            let is_cut = |blank| !text[..blank].contains(['{', '\'', '"']);
            if text.find(' ').is_some_and(is_cut) { format!("{{{text}}}") } else { text.clone() }
        }
        Value::List(all) => all.iter().map(show_value).collect::<Vec<_>>().join(","),
        Value::Nested(options) => options.show(),
        Value::Pipeline(pipeline) => pipeline.to_string(),
    }
}

fn parse_value(kind: &Kind, text: &str, registry: &Registry) -> Result<Value, String> {
    let wrong = |what| format!("'{text}' value invalid for {what} argument!");
    Ok(match kind {
        Kind::Flag => match text {
            "" | "true" | "TRUE" | "True" | "1" => Value::Flag(true),
            "false" | "FALSE" | "False" | "0" => Value::Flag(false),
            _ => {
                return Err(format!("'{text}' is invalid value for boolean argument! Try 0 or 1"));
            }
        },
        Kind::Int => Value::Int(text.parse().map_err(|_| wrong("integer"))?),
        Kind::Count => {
            let number = text.parse().ok().filter(|number| *number >= 0);
            Value::Int(number.ok_or_else(|| wrong("uint"))?)
        }
        Kind::Text => Value::Text(text.to_owned()),
        Kind::Choice(words) if words.contains(&text) => Value::Text(text.to_owned()),
        Kind::Choice(_) => return Err(format!("Cannot find option named '{text}'!")),
        Kind::List(of) => {
            let parts = split_list(text);
            let all: Result<_, _> =
                parts.into_iter().map(|part| parse_value(of, part, registry)).collect();
            Value::List(all?)
        }
        Kind::Nested(defs) => {
            let mut options = Options::new(defs);
            options.parse(text, registry)?;
            Value::Nested(options)
        }
        Kind::Pipeline => Value::Pipeline(registry.parse(text)?),
    })
}

/// Where a letter is, outside of braces and quotes. `text[start..]` is searched.
fn find(text: &str, start: usize, wanted: u8) -> Option<usize> {
    // What has to end before the search goes on, the innermost last.
    let mut open = vec![wanted];
    for (at, &letter) in text.as_bytes().iter().enumerate().skip(start) {
        let waits_for = *open.last()?;
        if letter == waits_for {
            open.pop();
        } else if !matches!(waits_for, b'"' | b'\'') {
            open.extend(end_of(letter));
        }
        if open.is_empty() {
            return Some(at);
        }
    }
    None
}

/// The letter that ends what a letter begins.
fn end_of(letter: u8) -> Option<u8> {
    match letter {
        b'{' => Some(b'}'),
        b'(' => Some(b')'),
        b'[' => Some(b']'),
        b'"' | b'\'' => Some(letter),
        _ => None,
    }
}

/// Takes the first bytes of a text, without blanks around them and without the quotes or braces
/// that hold them together.
fn take<'a>(text: &mut &'a str, size: usize) -> &'a str {
    let (part, rest) = text.split_at(size);
    let part = part.trim();
    *text = rest.trim_start();
    if part.len() <= 1 {
        return part;
    }
    let inside = part.get(1..part.len() - 1).unwrap_or(part).trim();
    let is_quoted =
        ['\'', '"'].iter().any(|&quote| part.starts_with(quote) && part.ends_with(quote));
    let is_braced = part.starts_with('{') && find(part, 1, b'}') == Some(part.len() - 1);
    if is_quoted || is_braced { inside } else { part }
}

fn split_list(mut text: &str) -> Vec<&str> {
    let mut parts = Vec::new();
    if text.is_empty() {
        return parts;
    }
    while let Some(comma) = find(text, 0, b',') {
        parts.push(take(&mut text, comma));
        text = &text[1..];
    }
    let rest = text.len();
    parts.push(take(&mut text, rest));
    parts
}

/// Takes the next `name=value` or `name` off a text.
fn next_option<'a>(text: &mut &'a str) -> (&'a str, &'a str) {
    let end = text.find([' ', '=']).unwrap_or(text.len());
    let has_value = text[end..].starts_with('=');
    let name = take(text, end);
    if !has_value {
        return (name, "");
    }
    *text = &text[1..];
    let end = end_of_value(text);
    (name, take(text, end))
}

/// Where a value ends: at the first blank outside of braces and quotes.
fn end_of_value(text: &str) -> usize {
    let letters = text.as_bytes();
    let (mut at, mut depth) = (0, 0_usize);
    while at < letters.len() {
        match letters[at] {
            b' ' if depth == 0 => return at,
            b'{' => depth += 1,
            b'}' => depth = depth.saturating_sub(1),
            quote @ (b'\'' | b'"') => {
                let end = text[at + 1..].bytes().position(|letter| letter == quote);
                at += end.map_or(0, |end| end + 1);
            }
            _ => {}
        }
        at += 1;
    }
    letters.len()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn options() -> Options {
        let inner =
            [OptionDef::list("list", Kind::Int, ""), OptionDef::new("s", Kind::Text, "", "")];
        let nested = Kind::Nested(Arc::new(inner));
        Options::new(&Arc::from([
            OptionDef::new("on", Kind::Flag, false, ""),
            OptionDef::new("number", Kind::Int, 10, ""),
            OptionDef::new("word", Kind::Choice(&["one", "two"]), "one", ""),
            OptionDef::new("text", Kind::Text, "", ""),
            OptionDef::list("list", Kind::Int, ""),
            OptionDef::list("texts", Kind::Text, ""),
            OptionDef::list("inner", nested, ""),
        ]))
    }
    fn given(text: &str) -> Result<Options, String> {
        let mut options = options();
        options.parse(text, &Registry::default()).map(|()| options)
    }

    #[test]
    fn values() {
        let all =
            given("on number=-3 word=two list=1,2 list=3 text='a b' texts={a,b{c,d}}").unwrap();
        assert!(all.flag("on"));
        assert_eq!(all.int("number"), -3);
        assert_eq!(all.limit("number"), None);
        assert_eq!(all.texts("list"), ["1", "2", "3"]);
        assert_eq!(all.texts("texts"), ["a", "b{c,d}"]);
        let shown = "{ list={1,2,3} number=-3 on=true text={a b} texts={a,b{c,d}} word=two}";
        assert_eq!(all.show(), shown);
    }
    #[test]
    fn shown_and_read_again() {
        for text in [
            "",
            "text=\"a b\"",
            "text=x{a=1 b=\" {} \"}",
            "texts={,}",
            "inner={list={1} s=foo},{list=2,3}",
            "inner={{list={1} s=foo},{s=bar}}",
        ] {
            let first = given(text).unwrap();
            let shown = first.show();
            let again = given(&shown[1..shown.len() - 1]).unwrap();
            assert_eq!(first, again, "{text}");
            assert_eq!(shown, again.show());
        }
        assert_eq!(given("inner={{list=1},{list=2}}").unwrap().list("inner").len(), 2);
        assert_eq!(given("texts={\"\"}").unwrap().texts("texts"), [""]);
        assert_eq!(given("texts={}").unwrap().texts("texts"), [""; 0]);
    }
    #[test]
    fn mistakes() {
        for (text, message) in [
            ("off", "<Pass-Options-Parser>: no such option off"),
            ("on=x", "for the --on option: 'x' is invalid value for boolean argument! Try 0 or 1"),
            ("list=1,x", "for the --list option: 'x' value invalid for integer argument!"),
            ("word=three", "for the --word option: Cannot find option named 'three'!"),
        ] {
            assert_eq!(given(text).unwrap_err(), message);
        }
        // Nothing that a user types may end the program.
        for text in
            ["text={", "text='", "text=}{", "=", "= =", "{", "text=\u{e9}\"", "inner={list={}"]
        {
            let _ = given(text);
        }
    }
}
