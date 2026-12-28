//! The regular expressions of LLVM: POSIX's extended ones, with back-references.
//!
//! POSIX takes the longest of the matches that start first, and the `regex` crate the first one
//! in the order of the pattern. So that crate only finds where a match starts, which it does fast,
//! and the code here finds where the match ends and what its groups hold.

use std::collections::BTreeSet;
use std::fmt::Write as _;
use std::ops::Range;
use std::rc::Rc;

/// How deep groups may be nested.
const MAX_DEPTH: usize = 100;
/// The largest count in `{...}`.
const MAX_COUNT: usize = 255;
/// The longest pattern that is given to the `regex` crate, where each back-reference is a copy
/// of its group.
const MAX_LENGTH: usize = 1 << 20;

type Result<T> = std::result::Result<T, &'static str>;

/// How a pattern is read.
#[derive(Clone, Copy, Default)]
pub struct Flags {
    /// Whether capital and small letters are the same.
    pub ignore_case: bool,
    /// Whether `^` and `$` match at each line, and `.` not at the end of one.
    pub by_line: bool,
}

/// A compiled regular expression.
pub struct Regex {
    node: Node,
    groups: usize,
    starts: regex::bytes::Regex,
}

/// What each group matched; the first is the whole match.
pub type Groups = Vec<Option<Range<usize>>>;

/// A set of bytes.
#[derive(Clone, Copy, PartialEq)]
struct Set([bool; 256]);

enum Node {
    Text(Vec<u8>),
    One(Box<Set>),
    LineStart,
    LineEnd,
    TextStart,
    TextEnd,
    WordStart,
    WordEnd,
    Seq(Vec<Node>),
    Any(Vec<Node>),
    Repeat {
        node: Box<Node>,
        min: usize,
        max: Option<usize>,
    },
    Group(usize, Rc<Node>),
    /// What a group matched, with that group's own pattern.
    Same(usize, Rc<Node>),
}

impl Regex {
    /// Compiles a pattern.
    ///
    /// # Errors
    /// LLVM's message about what is wrong with it.
    pub fn new(pattern: &[u8], flags: Flags) -> Result<Self> {
        let mut parser = Parser { rest: pattern, flags, groups: Vec::new(), depth: 0 };
        let node = parser.alternatives()?;
        if !parser.rest.is_empty() {
            return Err("parentheses not balanced");
        }
        let mut text = String::new();
        node.write(&mut text)?;
        let starts = regex::bytes::Regex::new(&text).map_err(|_| "out of memory")?;
        Ok(Self { node, groups: parser.groups.len(), starts })
    }
    /// How many groups the pattern has.
    #[must_use]
    pub fn groups(&self) -> usize {
        self.groups
    }
    /// Finds the longest of the matches that start first.
    #[must_use]
    pub fn find(&self, text: &[u8]) -> Option<Groups> {
        let mut from = 0;
        while from <= text.len() {
            let start = self.starts.find_at(text, from)?.start();
            if let Some(groups) = self.longest(text, start) {
                return Some(groups);
            }
            from = start + 1;
        }
        None
    }
    /// The longest match that starts here. There may be none, since the search for the start takes
    /// a back-reference for any text that its group can match.
    fn longest(&self, text: &[u8], start: usize) -> Option<Groups> {
        let mut matcher = Matcher { text, groups: vec![None; self.groups + 1] };
        for end in matcher.ends(&self.node, &[start]).into_iter().rev() {
            matcher.groups.fill(None);
            if matcher.fits(&self.node, start, end) {
                matcher.groups[0] = Some(start..end);
                return Some(matcher.groups);
            }
        }
        None
    }
}

/// Writes a text so that it stands for itself in a pattern.
#[must_use]
pub fn escape(text: &[u8]) -> Vec<u8> {
    let mut escaped = Vec::with_capacity(text.len());
    for &byte in text {
        if b"()^$|*+?.[]\\{}".contains(&byte) {
            escaped.push(b'\\');
        }
        escaped.push(byte);
    }
    escaped
}

struct Parser<'a> {
    rest: &'a [u8],
    flags: Flags,
    /// The groups so far; those that are still open are empty.
    groups: Vec<Option<Rc<Node>>>,
    depth: usize,
}

impl Parser<'_> {
    fn next(&mut self) -> Option<u8> {
        let (&first, rest) = self.rest.split_first()?;
        self.rest = rest;
        Some(first)
    }
    fn eat(&mut self, text: &[u8]) -> bool {
        let rest = self.rest.strip_prefix(text);
        self.rest = rest.unwrap_or(self.rest);
        rest.is_some()
    }
    fn alternatives(&mut self) -> Result<Node> {
        let mut all = vec![self.sequence()?];
        while self.eat(b"|") {
            all.push(self.sequence()?);
        }
        Ok(if all.len() == 1 { all.remove(0) } else { Node::Any(all) })
    }
    fn sequence(&mut self) -> Result<Node> {
        let mut nodes = Vec::new();
        while !matches!(self.rest.first(), None | Some(b'|')) {
            if self.depth > 0 && self.rest[0] == b')' {
                break;
            }
            let anchor = self.rest[0] == b'^';
            let node = self.single()?;
            let node = self.repeated(node, anchor)?;
            match (nodes.last_mut(), node) {
                (Some(Node::Text(text)), Node::Text(more)) => text.extend(more),
                (_, node) => nodes.push(node),
            }
        }
        if nodes.is_empty() {
            return Err("empty (sub)expression");
        }
        Ok(Node::Seq(nodes))
    }
    fn single(&mut self) -> Result<Node> {
        Ok(match self.next().unwrap_or(0) {
            b'(' => return self.group(),
            b')' => return Err("parentheses not balanced"),
            b'^' if self.flags.by_line => Node::LineStart,
            b'^' => Node::TextStart,
            b'$' if self.flags.by_line => Node::LineEnd,
            b'$' => Node::TextEnd,
            b'|' => return Err("empty (sub)expression"),
            b'*' | b'+' | b'?' => return Err("repetition-operator operand invalid"),
            b'{' if self.rest.first().is_some_and(u8::is_ascii_digit) => {
                return Err("repetition-operator operand invalid");
            }
            b'.' => {
                let mut set = Set([true; 256]);
                set.0[usize::from(b'\n')] = !self.flags.by_line;
                Node::One(Box::new(set))
            }
            b'[' => return self.brackets(),
            b'\\' => return self.escaped(),
            byte => self.byte(byte),
        })
    }
    fn byte(&self, byte: u8) -> Node {
        if self.flags.ignore_case && byte.is_ascii_alphabetic() {
            let mut set = Set([false; 256]);
            set.add(byte..=byte, true);
            return Node::One(Box::new(set));
        }
        Node::Text(vec![byte])
    }
    fn group(&mut self) -> Result<Node> {
        let number = self.groups.len();
        self.groups.push(None);
        self.depth += 1;
        if self.depth > MAX_DEPTH {
            return Err("out of memory");
        }
        if self.rest.is_empty() {
            return Err("parentheses not balanced");
        }
        let empty = self.rest[0] == b')';
        let node = Rc::new(if empty { Node::Seq(Vec::new()) } else { self.alternatives()? });
        if !self.eat(b")") {
            return Err("parentheses not balanced");
        }
        self.depth -= 1;
        self.groups[number] = Some(Rc::clone(&node));
        Ok(Node::Group(number + 1, node))
    }
    /// What follows a backslash: the number of a group, or a character that stands for itself.
    fn escaped(&mut self) -> Result<Node> {
        let byte = self.next().ok_or("trailing backslash (\\)")?;
        let number = if byte == b'g' && self.eat(b"{") {
            let number = self.count()?;
            if number < 10 || !self.eat(b"}") {
                return Err("repetition-operator operand invalid");
            }
            number
        } else if matches!(byte, b'1'..=b'9') {
            usize::from(byte - b'0')
        } else {
            return Ok(self.byte(byte));
        };
        let group = self.groups.get(number - 1).cloned().flatten();
        group.map(|group| Node::Same(number, group)).ok_or("invalid backreference number")
    }
    fn count(&mut self) -> Result<usize> {
        let mut count = 0;
        while let Some(digit) = self.rest.first().filter(|byte| byte.is_ascii_digit()) {
            count = count * 10 + usize::from(digit - b'0');
            if count > MAX_COUNT {
                return Err("invalid repetition count(s)");
            }
            self.rest = &self.rest[1..];
        }
        Ok(count)
    }
    /// Reads `*`, `+`, `?` or `{...}` after a node.
    fn repeated(&mut self, node: Node, anchor: bool) -> Result<Node> {
        let Some((min, max)) = self.repetition()? else { return Ok(node) };
        if anchor || self.repetition()?.is_some() {
            return Err("repetition-operator operand invalid");
        }
        Ok(Node::Repeat { node: Box::new(node), min, max })
    }
    fn repetition(&mut self) -> Result<Option<(usize, Option<usize>)>> {
        let counts = match self.rest {
            [b'*', ..] => (0, None),
            [b'+', ..] => (1, None),
            [b'?', ..] => (0, Some(1)),
            [b'{', digit, ..] if digit.is_ascii_digit() => {
                self.next();
                return self.counts().map(Some);
            }
            _ => return Ok(None),
        };
        self.next();
        Ok(Some(counts))
    }
    /// Reads the numbers of `{...}` and the closing brace.
    fn counts(&mut self) -> Result<(usize, Option<usize>)> {
        let min = self.count()?;
        let mut max = Some(min);
        if self.eat(b",") {
            let more = self.rest.first().is_some_and(u8::is_ascii_digit);
            max = if more { Some(self.count()?) } else { None };
        }
        if !self.rest.contains(&b'}') {
            return Err("braces not balanced");
        }
        if !self.eat(b"}") || max.is_some_and(|max| max < min) {
            return Err("invalid repetition count(s)");
        }
        Ok((min, max))
    }
    fn brackets(&mut self) -> Result<Node> {
        if self.eat(b"[:<:]]") {
            return Ok(Node::WordStart);
        }
        if self.eat(b"[:>:]]") {
            return Ok(Node::WordEnd);
        }
        let mut set = Set([false; 256]);
        let inverted = self.eat(b"^");
        if self.eat(b"]") {
            set.add(b']'..=b']', false);
        } else if self.eat(b"-") {
            set.add(b'-'..=b'-', false);
        }
        while !matches!(self.rest, [] | [b']', ..] | [b'-', b']', ..]) {
            self.bracket_term(&mut set)?;
        }
        if self.eat(b"-") {
            set.add(b'-'..=b'-', false);
        }
        if !self.eat(b"]") {
            return Err("brackets ([ ]) not balanced");
        }
        if inverted {
            set.0.iter_mut().for_each(|has| *has = !*has);
            set.0[usize::from(b'\n')] &= !self.flags.by_line;
        }
        Ok(Node::One(Box::new(set)))
    }
    /// Reads one byte, range or class between brackets.
    fn bracket_term(&mut self, set: &mut Set) -> Result<()> {
        if self.eat(b"[:") {
            let end = self.rest.windows(2).position(|two| two == b":]");
            let end = end.ok_or("brackets ([ ]) not balanced")?;
            let class = class(&self.rest[..end]).ok_or("invalid character class")?;
            (0..=255).filter(class).for_each(|byte| set.add(byte..=byte, self.flags.ignore_case));
            self.rest = &self.rest[end + 2..];
            return Ok(());
        }
        if self.rest[0] == b'-' {
            return Err("invalid character range");
        }
        let first = self.symbol()?;
        let mut last = first;
        if matches!(self.rest, [b'-', next, ..] if *next != b']') {
            self.next();
            last = if self.eat(b"-") { b'-' } else { self.symbol()? };
        }
        if first > last {
            return Err("invalid character range");
        }
        set.add(first..=last, self.flags.ignore_case);
        Ok(())
    }
    /// Reads a byte between brackets, which may be written as `[.x.]` or `[=x=]`.
    fn symbol(&mut self) -> Result<u8> {
        let symbol = match *self.rest {
            [b'[', b'.', symbol, b'.', b']', ..] | [b'[', b'=', symbol, b'=', b']', ..] => symbol,
            [b'[', b'.' | b'=', ..] => return Err("invalid collating element"),
            _ => return self.next().ok_or("brackets ([ ]) not balanced"),
        };
        self.rest = &self.rest[5..];
        Ok(symbol)
    }
}

/// The test for a class such as `alpha`.
fn class(name: &[u8]) -> Option<fn(&u8) -> bool> {
    Some(match name {
        b"alnum" => u8::is_ascii_alphanumeric,
        b"alpha" => u8::is_ascii_alphabetic,
        b"blank" => |byte| matches!(byte, b' ' | b'\t'),
        b"cntrl" => u8::is_ascii_control,
        b"digit" => u8::is_ascii_digit,
        b"graph" => u8::is_ascii_graphic,
        b"lower" => u8::is_ascii_lowercase,
        b"print" => |byte| matches!(byte, b' '..=b'~'),
        b"punct" => u8::is_ascii_punctuation,
        b"space" => |byte| matches!(byte, b' ' | b'\t'..=b'\r'),
        b"upper" => u8::is_ascii_uppercase,
        b"xdigit" => u8::is_ascii_hexdigit,
        _ => return None,
    })
}

impl Set {
    fn add(&mut self, bytes: std::ops::RangeInclusive<u8>, ignore_case: bool) {
        for byte in bytes {
            self.0[usize::from(byte)] = true;
            if ignore_case {
                self.0[usize::from(byte.to_ascii_lowercase())] = true;
                self.0[usize::from(byte.to_ascii_uppercase())] = true;
            }
        }
    }
    fn has(&self, byte: u8) -> bool {
        self.0[usize::from(byte)]
    }
    /// Writes the set for the `regex` crate.
    fn write(&self, out: &mut String) {
        if self.0 == [false; 256] {
            return out.push_str(r"[^\x00-\xff]");
        }
        out.push('[');
        let mut byte = 0;
        while byte < 256 {
            let length = self.0[byte..].iter().take_while(|has| **has).count();
            if length > 0 {
                let _ = write!(out, r"\x{byte:02x}-\x{:02x}", byte + length - 1);
            }
            byte += length + 1;
        }
        out.push(']');
    }
}

impl Node {
    /// Writes the pattern for the `regex` crate.
    fn write(&self, out: &mut String) -> Result<()> {
        if out.len() > MAX_LENGTH {
            return Err("out of memory");
        }
        match self {
            Self::Text(text) => text.iter().for_each(|byte| {
                let _ = write!(out, r"(?-u:\x{byte:02x})");
            }),
            Self::One(set) => {
                out.push_str("(?-u:");
                set.write(out);
                out.push(')');
            }
            Self::LineStart => out.push_str("(?m:^)"),
            Self::LineEnd => out.push_str("(?m:$)"),
            Self::TextStart => out.push('^'),
            Self::TextEnd => out.push('$'),
            Self::WordStart => out.push_str(r"(?-u:\b{start})"),
            Self::WordEnd => out.push_str(r"(?-u:\b{end})"),
            Self::Seq(nodes) => return nodes.iter().try_for_each(|node| node.write(out)),
            Self::Any(nodes) => {
                for (number, node) in nodes.iter().enumerate() {
                    out.push_str(if number == 0 { "(?:" } else { "|" });
                    node.write(out)?;
                }
                out.push(')');
            }
            Self::Repeat { node, min, max } => {
                out.push_str("(?:");
                node.write(out)?;
                let max = max.map_or(String::new(), |max| max.to_string());
                let _ = write!(out, "){{{min},{max}}}");
            }
            Self::Group(_, node) | Self::Same(_, node) => {
                out.push_str("(?:");
                node.write(out)?;
                out.push(')');
            }
        }
        Ok(())
    }
}

struct Matcher<'a> {
    text: &'a [u8],
    groups: Groups,
}

impl Matcher<'_> {
    /// Where the matches of a node end that start at any of the given places, in order.
    fn ends(&self, node: &Node, starts: &[usize]) -> Vec<usize> {
        match node {
            Node::Text(text) => self.after(text, starts),
            Node::One(set) => {
                let fits = |at: &usize| self.text.get(*at).is_some_and(|byte| set.has(*byte));
                starts.iter().copied().filter(fits).map(|at| at + 1).collect()
            }
            Node::LineStart
            | Node::LineEnd
            | Node::TextStart
            | Node::TextEnd
            | Node::WordStart
            | Node::WordEnd => {
                starts.iter().copied().filter(|at| self.is_border(node, *at)).collect()
            }
            Node::Seq(nodes) => {
                nodes.iter().fold(starts.to_vec(), |starts, node| self.ends(node, &starts))
            }
            Node::Any(nodes) => {
                let all: BTreeSet<_> =
                    nodes.iter().flat_map(|node| self.ends(node, starts)).collect();
                all.into_iter().collect()
            }
            Node::Repeat { node, min, max } => self.repeated_ends(node, *min, *max, starts),
            Node::Group(_, node) => self.ends(node, starts),
            Node::Same(number, node) => match &self.groups[*number] {
                Some(group) => self.after(&self.text[group.clone()], starts),
                None => self.ends(node, starts),
            },
        }
    }
    /// Whether a line or a word starts or ends here, as the node says.
    fn is_border(&self, node: &Node, at: usize) -> bool {
        let before = at.checked_sub(1).map(|at| self.text[at]);
        let after = self.text.get(at).copied();
        let word = |byte: Option<u8>| {
            byte.is_some_and(|byte| byte.is_ascii_alphanumeric() || byte == b'_')
        };
        match node {
            Node::LineStart => matches!(before, None | Some(b'\n')),
            Node::LineEnd => matches!(after, None | Some(b'\n')),
            Node::TextStart => before.is_none(),
            Node::TextEnd => after.is_none(),
            Node::WordStart => !word(before) && word(after),
            _ => word(before) && !word(after),
        }
    }
    fn after(&self, text: &[u8], starts: &[usize]) -> Vec<usize> {
        let fits = |at: &usize| self.text[*at..].starts_with(text);
        starts.iter().copied().filter(fits).map(|at| at + text.len()).collect()
    }
    fn repeated_ends(
        &self,
        node: &Node,
        min: usize,
        max: Option<usize>,
        starts: &[usize],
    ) -> Vec<usize> {
        let mut now = starts.to_vec();
        for _ in 0..min {
            now = self.ends(node, &now);
        }
        let mut all: BTreeSet<_> = now.iter().copied().collect();
        let mut count = min;
        while !now.is_empty() && max.is_none_or(|max| count < max) {
            // A place that was reached before leads nowhere new.
            now = self.ends(node, &now).into_iter().filter(|at| all.insert(*at)).collect();
            count += 1;
        }
        all.into_iter().collect()
    }
    /// Whether a node matches exactly this part of the text. Sets the groups inside it.
    fn fits(&mut self, node: &Node, from: usize, to: usize) -> bool {
        match node {
            Node::Seq(nodes) => self.sequence_fits(nodes, from, to),
            Node::Any(nodes) => nodes.iter().any(|node| {
                self.ends(node, &[from]).binary_search(&to).is_ok() && self.fits(node, from, to)
            }),
            Node::Group(number, node) => {
                let fits = self.fits(node, from, to);
                self.groups[*number] = fits.then_some(from..to);
                fits
            }
            Node::Same(number, _) => {
                let group = self.groups[*number].clone();
                group.is_some_and(|group| self.text[group] == self.text[from..to])
            }
            Node::Repeat { node, .. } => {
                self.last_repetition(node, from, to);
                true
            }
            _ => true,
        }
    }
    /// Sets the groups inside a repeated node, which keep what the last repetition matched.
    /// Each repetition takes as much as it can, as in LLVM.
    fn last_repetition(&mut self, node: &Node, from: usize, to: usize) {
        if !node.has_groups() {
            return;
        }
        let mut last = None;
        let mut at = from;
        while let Some(end) = self.ends(node, &[at]).into_iter().rfind(|end| *end <= to) {
            if end == at {
                break;
            }
            last = Some(at..end);
            at = end;
        }
        if let Some(last) = last {
            self.fits(node, last.start, last.end);
        }
    }
    /// Whether some nodes match this part of the text one after the other. Each takes as much as
    /// the ones after it allow.
    fn sequence_fits(&mut self, nodes: &[Node], from: usize, to: usize) -> bool {
        let Some((first, rest)) = nodes.split_first() else { return from == to };
        let ends = self.ends(first, &[from]);
        let one = ends.len() == 1;
        for end in ends.into_iter().rev().filter(|end| *end <= to) {
            let before = self.groups.clone();
            let possible = one || self.sequence_ends(rest, end).binary_search(&to).is_ok();
            if possible && self.fits(first, from, end) && self.sequence_fits(rest, end, to) {
                return true;
            }
            self.groups = before;
        }
        false
    }
    fn sequence_ends(&self, nodes: &[Node], from: usize) -> Vec<usize> {
        nodes.iter().fold(vec![from], |starts, node| self.ends(node, &starts))
    }
}

impl Node {
    fn has_groups(&self) -> bool {
        match self {
            Self::Group(..) => true,
            Self::Seq(nodes) | Self::Any(nodes) => nodes.iter().any(Self::has_groups),
            Self::Repeat { node, .. } => node.has_groups(),
            _ => false,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn groups(pattern: &str, text: &str) -> Option<Vec<Option<String>>> {
        let flags = Flags { by_line: true, ..Flags::default() };
        let found = Regex::new(pattern.as_bytes(), flags).unwrap().find(text.as_bytes())?;
        Some(found.into_iter().map(|group| group.map(|at| text[at].to_owned())).collect())
    }
    fn whole(pattern: &str, text: &str) -> Option<String> {
        groups(pattern, text)?.remove(0)
    }

    #[test]
    fn takes_the_longest_match() {
        assert_eq!(whole("a|ab|abc", "xabcd").as_deref(), Some("abc"));
        assert_eq!(whole("(a|ab)(c|bcd)(d*)", "abcd").as_deref(), Some("abcd"));
        assert_eq!(whole("[^x]*", "ab\ncd").as_deref(), Some("ab"));
        assert_eq!(whole("^b.*$", "ab\nbc\nd").as_deref(), Some("bc"));
        assert_eq!(whole("a{2,3}", "aaaa").as_deref(), Some("aaa"));
    }

    #[test]
    fn lines_mean_nothing_if_not_asked_for() {
        let find = |pattern: &str| {
            let regex = Regex::new(pattern.as_bytes(), Flags::default()).unwrap();
            regex.find(b"ab\ncd").map(|groups| groups[0].clone().unwrap())
        };
        assert_eq!(find("b.c"), Some(1..4));
        assert_eq!(find("[^x]*"), Some(0..5));
        assert_eq!(find("b$|^c"), None);
        assert_eq!(find("^a|d$"), Some(0..1));
        assert_eq!(find("d$"), Some(4..5));
    }

    #[test]
    fn groups_and_references() {
        let some = |text: &str| Some(text.to_owned());
        assert_eq!(
            groups("(a*)(ab)*(b*)", "abb"),
            Some(vec![some("abb"), some("a"), None, some("bb")])
        );
        assert_eq!(groups("(.)*", "abc").unwrap()[1], some("c"));
        // The longest first group has no equal after it, so a shorter one is taken.
        assert_eq!(groups("(a+)b\\1$", "aaba").unwrap(), [some("aba"), some("a")]);
        assert_eq!(whole("(%[0-9]+) = \\1,", "%12 = %1, %3 = %3,").as_deref(), Some("%3 = %3,"));
    }

    #[test]
    fn refuses_what_llvm_refuses() {
        let error = |pattern: &str| Regex::new(pattern.as_bytes(), Flags::default()).err();
        assert_eq!(error("a**"), Some("repetition-operator operand invalid"));
        assert_eq!(error("(|a)"), Some("empty (sub)expression"));
        assert_eq!(error("a)"), Some("parentheses not balanced"));
        assert_eq!(error("a{3,1}"), Some("invalid repetition count(s)"));
        assert_eq!(error("a{2"), Some("braces not balanced"));
        assert_eq!(error("[a"), Some("brackets ([ ]) not balanced"));
        assert_eq!(error("[[:foo:]]"), Some("invalid character class"));
        assert_eq!(error("\\2"), Some("invalid backreference number"));
        assert_eq!(error(&"(".repeat(100_000)), Some("out of memory"));
    }

    proptest::proptest! {
        #[test]
        fn never_panics(
            pattern in "[-ab^$.*+?(){}|\\[\\]\\\\,:=0-3g]{0,16}",
            text in "[ab\\-1\n]{0,12}",
            by_line: bool,
        ) {
            if let Ok(regex) = Regex::new(pattern.as_bytes(), Flags { ignore_case: true, by_line }) {
                let _ = regex.find(text.as_bytes());
            }
        }
    }
}
