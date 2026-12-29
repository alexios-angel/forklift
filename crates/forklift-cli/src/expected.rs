//! Compares messages with the `expected-error` comments in a file.
//!
//! The comments and the messages about them are those of `SourceMgrDiagnosticVerifierHandler` in
//! `mlir/lib/IR/Diagnostics.cpp` of LLVM 23.1.4.

use std::sync::LazyLock;

use forklift_filecheck::regex as llvm;
use forklift_ir::location::Severity;
use regex::{Captures, Regex};

/// The messages that a file says to expect.
pub struct Expected {
    messages: Vec<Message>,
    /// Whether messages that weren't expected are let through.
    pub only_expected: bool,
    /// What went wrong, written as compilers do.
    pub failures: String,
}

struct Message {
    severity: Severity,
    /// The line it is about, or nothing if that is unknown.
    line: Option<usize>,
    /// The line and column of the comment, counted from 1.
    place: (usize, usize),
    text: String,
    pattern: Option<llvm::Regex>,
    seen: bool,
}

static COMMENT: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(
        r"expected-(error|note|remark|warning)(-re)? *(@([+-][0-9]+|above|below|unknown))? *\{\{(.*)\}\}$",
    )
    .expect("a pattern that is right")
});

fn word(severity: Severity) -> &'static str {
    match severity {
        Severity::Error => "error",
        Severity::Warning => "warning",
        Severity::Remark => "remark",
        Severity::Note => "note",
        Severity::Plain | Severity::Output => "text",
    }
}

impl Message {
    fn new(found: &Captures<'_>, place: (usize, usize)) -> Result<Self, String> {
        let severity = match &found[1] {
            "error" => Severity::Error,
            "warning" => Severity::Warning,
            "remark" => Severity::Remark,
            _ => Severity::Note,
        };
        let text = found[5].to_owned();
        let pattern = found.get(2).map(|_| pattern(&text)).transpose()?;
        let line = match found.get(4).map_or("", |place| place.as_str()) {
            "unknown" => None,
            offset => place.0.checked_add_signed(offset.parse().unwrap_or(0)),
        };
        Ok(Self { severity, line, place, text, pattern, seen: false })
    }
}

impl Expected {
    /// Finds the comments.
    pub fn new(file: &str, text: &str) -> Self {
        let mut all = Self { messages: Vec::new(), only_expected: false, failures: String::new() };
        let mut last_other_line = 0;
        // The messages about the next line without a comment.
        let mut waiting = Vec::new();
        for (line, content) in (1..).zip(text.split('\n')) {
            let Some(found) = COMMENT.captures(content.trim_end()) else {
                waiting.drain(..).for_each(|at: usize| all.messages[at].line = Some(line));
                last_other_line = line;
                continue;
            };
            let place = (line, found.get(0).map_or(0, |all| all.start()) + 1);
            let mut message = match Message::new(&found, place) {
                Ok(message) => message,
                Err(problem) => {
                    all.fail(file, content, place, &problem);
                    continue;
                }
            };
            match found.get(4).map_or("", |place| place.as_str()) {
                "above" => message.line = Some(last_other_line),
                "below" => {
                    waiting.push(all.messages.len());
                    message.line = Some(text.split('\n').count());
                }
                _ => {}
            }
            all.messages.push(message);
        }
        all
    }
    fn fail(&mut self, file: &str, line: &str, place: (usize, usize), message: &str) {
        let indent = " ".repeat(place.1 - 1);
        self.failures +=
            &format!("{file}:{}:{}: error: {message}\n{line}\n{indent}^\n", place.0, place.1);
    }
    /// Notes a message. The result is what is wrong if it wasn't expected.
    pub fn see(&mut self, severity: Severity, line: Option<u32>, text: &str) -> Option<String> {
        let line = line.map(|line| line as usize);
        let mut other_kind = None;
        for message in self.messages.iter_mut().filter(|message| message.line == line) {
            let same = match &message.pattern {
                Some(pattern) => pattern.find(text.as_bytes()).is_some(),
                None => text.contains(&message.text),
            };
            if same && message.severity == severity {
                message.seen = true;
                return None;
            }
            if same {
                other_kind = Some(message.severity);
            }
        }
        if self.only_expected {
            return None;
        }
        Some(match other_kind {
            Some(other) => {
                let (got, wanted) = (word(severity), word(other));
                format!("'{got}' diagnostic emitted when expecting a '{wanted}'")
            }
            None => format!("unexpected {}: {text}", word(severity)),
        })
    }
    /// Adds a failure for each expected message that never came.
    pub fn finish(&mut self, file: &str, text: &str) {
        let lines: Vec<_> = text.split('\n').collect();
        for message in std::mem::take(&mut self.messages) {
            if !message.seen {
                let what = format!(
                    "expected {} \"{}\" was not produced",
                    word(message.severity),
                    message.text
                );
                self.fail(file, lines[message.place.0 - 1], message.place, &what);
            }
        }
    }
}

/// Turns text with `{{...}}` parts into a pattern.
fn pattern(text: &str) -> Result<llvm::Regex, String> {
    let compile = |pattern: &[u8]| {
        let regex = llvm::Regex::new(pattern, llvm::Flags::default());
        regex.map_err(|error| format!("invalid regex: {error}"))
    };
    let mut pattern = Vec::new();
    let mut rest = text;
    while let Some((before, after)) = rest.split_once("{{") {
        let Some((inside, after)) = after.split_once("}}") else {
            return Err("found start of regex with no end '}}'".into());
        };
        compile(inside.as_bytes())?;
        pattern.extend(llvm::escape(before.as_bytes()));
        pattern.extend(format!("({inside})").bytes());
        rest = after;
    }
    pattern.extend(llvm::escape(rest.as_bytes()));
    compile(&pattern)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finds_lines() {
        let text = "op\n// expected-error@above {{one}}\n// expected-note@below {{two}}\n\
                    // expected-error-re@+1 {{a{{[0-9]+}}b}}\nx\n// expected-error@unknown {{z}}";
        let mut all = Expected::new("f", text);
        assert_eq!(all.see(Severity::Error, Some(1), "say one"), None);
        assert_eq!(all.see(Severity::Note, Some(5), "two"), None);
        assert!(all.see(Severity::Error, Some(5), "ab").is_some());
        assert_eq!(all.see(Severity::Error, Some(5), "a12b"), None);
        let wrong_kind = all.see(Severity::Warning, None, "z").unwrap_or_default();
        assert_eq!(wrong_kind, "'warning' diagnostic emitted when expecting a 'error'");
        all.finish("f", text);
        assert_eq!(all.failures.matches("was not produced").count(), 1);
    }
}
