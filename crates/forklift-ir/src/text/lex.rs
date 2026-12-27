//! Cuts MLIR's text into tokens, by the rules of `mlir/lib/AsmParser/Lexer.cpp` in LLVM 23.1.4.

use super::bytes_to_text;

/// What a token is.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Kind {
    /// A name that isn't a keyword.
    Word,
    /// A word that the grammar uses, such as `memref`.
    Keyword,
    /// `i32`, `si8` and `ui8`.
    IntType,
    /// Digits, or `0x` and hexadecimal digits.
    Integer,
    /// A number with a dot.
    Float,
    /// Text in quotes.
    String,
    /// `%name`
    Percent,
    /// `^name`
    Caret,
    /// `#name`
    Hash,
    /// `!name`
    Exclamation,
    /// `@name` or `@"name"`
    At,
    /// Punctuation. [`Token::is`] tells which.
    Mark(&'static str),
    /// The end of the text.
    End,
    /// What isn't a token. The message is in [`Lexer::error`].
    Error,
}

/// A piece of the text.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Token {
    /// What it is.
    pub kind: Kind,
    /// Where it begins.
    pub start: usize,
    /// Where it ends.
    pub end: usize,
}

const KEYWORDS: &[&str] = &[
    "affine_map",
    "affine_set",
    "array",
    "attributes",
    "bf16",
    "ceildiv",
    "complex",
    "dense",
    "dense_resource",
    "distinct",
    "f128",
    "f16",
    "f32",
    "f4E2M1FN",
    "f64",
    "f6E2M3FN",
    "f6E3M2FN",
    "f80",
    "f8E3M4",
    "f8E4M3",
    "f8E4M3B11FNUZ",
    "f8E4M3FN",
    "f8E4M3FNUZ",
    "f8E5M2",
    "f8E5M2FNUZ",
    "f8E8M0FNU",
    "false",
    "floordiv",
    "for",
    "func",
    "index",
    "loc",
    "max",
    "memref",
    "min",
    "mod",
    "none",
    "offset",
    "size",
    "sparse",
    "step",
    "strided",
    "symbol",
    "tensor",
    "tf32",
    "to",
    "token",
    "true",
    "tuple",
    "type",
    "unit",
    "vector",
];

/// Goes through a text.
pub(super) struct Lexer<'a> {
    pub(super) text: &'a str,
    pub(super) at: usize,
    /// The place and the message of the last [`Kind::Error`].
    pub(super) error: Option<(usize, &'static str)>,
}

impl<'a> Lexer<'a> {
    pub(super) fn new(text: &'a str, at: usize) -> Self {
        Self { text, at, error: None }
    }
    /// The byte at a distance from here, and 0 after the end.
    fn peek(&self, ahead: usize) -> u8 {
        self.text.as_bytes().get(self.at + ahead).copied().unwrap_or(0)
    }
    fn skip(&mut self, accept: impl Fn(u8) -> bool) {
        while self.at < self.text.len() && accept(self.peek(0)) {
            self.at += 1;
        }
    }
    fn fail(&mut self, at: usize, message: &'static str) -> Kind {
        self.error = Some((at, message));
        Kind::Error
    }
    pub(super) fn next(&mut self) -> Token {
        loop {
            self.skip(|byte| matches!(byte, b' ' | b'\t' | b'\n' | b'\r' | 0));
            if self.peek(0) != b'/' || self.peek(1) != b'/' {
                break;
            }
            self.skip(|byte| byte != b'\n' && byte != b'\r');
        }
        let start = self.at;
        let kind = if start == self.text.len() { Kind::End } else { self.token() };
        Token { kind, start, end: self.at }
    }
    fn token(&mut self) -> Kind {
        let start = self.at;
        let first = self.peek(0);
        self.at += 1;
        let mark = |lexer: &mut Self, text: &'static str| {
            lexer.at = start + text.len();
            Kind::Mark(text)
        };
        match first {
            b'a'..=b'z' | b'A'..=b'Z' | b'_' => self.word(start),
            b'0'..=b'9' => self.number(first),
            b'"' => self.string(),
            b'@' => self.symbol(),
            b'#' if self.peek(0) == b'-' && self.peek(1) == b'}' => mark(self, "#-}"),
            b'#' => self.prefixed(Kind::Hash, "invalid attribute name"),
            b'%' => self.prefixed(Kind::Percent, "invalid SSA name"),
            b'^' => self.prefixed(Kind::Caret, "invalid block name"),
            b'!' => self.prefixed(Kind::Exclamation, "invalid type identifier"),
            b'{' if self.peek(0) == b'-' && self.peek(1) == b'#' => mark(self, "{-#"),
            b'-' if self.peek(0) == b'>' => mark(self, "->"),
            b'.' if self.peek(0) == b'.' && self.peek(1) == b'.' => mark(self, "..."),
            b'.' => self.fail(start + 1, "expected three consecutive dots for an ellipsis"),
            b':' => mark(self, ":"),
            b',' => mark(self, ","),
            b'(' => mark(self, "("),
            b')' => mark(self, ")"),
            b'{' => mark(self, "{"),
            b'}' => mark(self, "}"),
            b'[' => mark(self, "["),
            b']' => mark(self, "]"),
            b'<' => mark(self, "<"),
            b'>' => mark(self, ">"),
            b'=' => mark(self, "="),
            b'+' => mark(self, "+"),
            b'*' => mark(self, "*"),
            b'-' => mark(self, "-"),
            b'?' => mark(self, "?"),
            b'|' => mark(self, "|"),
            b'/' => mark(self, "/"),
            _ => {
                // The whole character, so that the token can be cut out of the text.
                self.skip(|byte| byte & 0xC0 == 0x80);
                self.fail(start, "unexpected character")
            }
        }
    }
    fn name(&mut self) {
        self.skip(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'_' | b'$' | b'.'));
    }
    fn word(&mut self, start: usize) -> Kind {
        self.name();
        let word = &self.text[start..self.at];
        let digits = word.trim_start_matches(['s', 'u']).strip_prefix('i');
        let is_int = digits.is_some_and(|d| !d.is_empty() && d.bytes().all(|b| b.is_ascii_digit()));
        if is_int && word.find('i') <= Some(1) {
            Kind::IntType
        } else if KEYWORDS.binary_search(&word).is_ok() {
            Kind::Keyword
        } else {
            Kind::Word
        }
    }
    fn number(&mut self, first: u8) -> Kind {
        if first == b'0' && self.peek(0) == b'x' {
            // `0xi32` is a 0 and then a word.
            if self.peek(1).is_ascii_hexdigit() {
                self.at += 1;
                self.skip(|byte| byte.is_ascii_hexdigit());
            }
            return Kind::Integer;
        }
        let digit = |byte: u8| byte.is_ascii_digit();
        self.skip(digit);
        if self.peek(0) != b'.' {
            return Kind::Integer;
        }
        self.at += 1;
        self.skip(digit);
        let sign = usize::from(matches!(self.peek(1), b'+' | b'-'));
        if matches!(self.peek(0), b'e' | b'E') && digit(self.peek(1 + sign)) {
            self.at += 1 + sign;
            self.skip(digit);
        }
        Kind::Float
    }
    fn prefixed(&mut self, kind: Kind, error: &'static str) -> Kind {
        let mark = |byte: u8| matches!(byte, b'$' | b'.' | b'_' | b'-');
        let first = self.peek(0);
        if first.is_ascii_digit() {
            self.skip(|byte| byte.is_ascii_digit());
        } else if first.is_ascii_alphabetic() || mark(first) {
            self.skip(|byte| byte.is_ascii_alphanumeric() || mark(byte));
        } else {
            return self.fail(self.at - 1, error);
        }
        kind
    }
    fn symbol(&mut self) -> Kind {
        match self.peek(0) {
            b'"' => {
                self.at += 1;
                if self.string() == Kind::Error { Kind::Error } else { Kind::At }
            }
            first if first.is_ascii_alphabetic() || first == b'_' => {
                self.name();
                Kind::At
            }
            _ => self.fail(self.at, "@ identifier expected to start with letter or '_'"),
        }
    }
    /// Reads on after a quote.
    fn string(&mut self) -> Kind {
        loop {
            self.skip(|byte| !matches!(byte, b'"' | b'\\' | b'\n' | 0x0B | 0x0C));
            let at = self.at;
            match self.peek(0) {
                b'"' => {
                    self.at += 1;
                    return Kind::String;
                }
                b'\\' if matches!(self.peek(1), b'"' | b'\\' | b'n' | b't') => self.at += 2,
                b'\\' if self.peek(1).is_ascii_hexdigit() && self.peek(2).is_ascii_hexdigit() => {
                    self.at += 3;
                }
                b'\\' => return self.fail(at, "unknown escape in string literal"),
                _ => return self.fail(at, "expected '\"' in string literal"),
            }
        }
    }
}

/// The value of a string token or of an `@"..."`, given with its quotes.
pub(super) fn string_value(spelling: &str) -> String {
    let inner = spelling.trim_start_matches('@');
    let inner = &inner[1..inner.len() - 1];
    if !inner.contains('\\') {
        return inner.to_owned();
    }
    let mut bytes = Vec::with_capacity(inner.len());
    let mut rest = super::text_to_bytes(inner).into_iter();
    while let Some(byte) = rest.next() {
        let escaped = if byte == b'\\' { rest.next() } else { None };
        bytes.push(match escaped {
            None => byte,
            Some(b'n') => b'\n',
            Some(b't') => b'\t',
            Some(mark @ (b'"' | b'\\')) => mark,
            Some(high) => hex_digit(high) << 4 | rest.next().map_or(0, hex_digit),
        });
    }
    bytes_to_text(&bytes)
}

/// The bytes in a string token such as `"0x1F2E"`.
pub(super) fn hex_string(spelling: &str) -> Option<Vec<u8>> {
    let digits = spelling[1..spelling.len() - 1].strip_prefix("0x")?.as_bytes();
    let valid = digits.len().is_multiple_of(2) && digits.iter().all(u8::is_ascii_hexdigit);
    valid.then(|| digits.chunks(2).map(|two| hex_digit(two[0]) << 4 | hex_digit(two[1])).collect())
}

fn hex_digit(digit: u8) -> u8 {
    char::from(digit).to_digit(16).and_then(|value| u8::try_from(value).ok()).unwrap_or(0)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn kinds(text: &str) -> Vec<Kind> {
        let mut lexer = Lexer::new(text, 0);
        std::iter::from_fn(|| Some(lexer.next().kind).filter(|&kind| kind != Kind::End)).collect()
    }

    #[test]
    fn tokens() {
        assert!(KEYWORDS.is_sorted());
        assert_eq!(kinds("i32 si8 ui i si x i3x"), {
            let word = Kind::Word;
            [Kind::IntType, Kind::IntType, word, word, word, word, word]
        });
        assert_eq!(kinds("0xi32 0x1F 1. 1.e5 1.5e+3 12"), {
            let (int, float) = (Kind::Integer, Kind::Float);
            [int, Kind::Word, int, float, float, float, int]
        });
        assert_eq!(kinds("-> {-# #-} // a\n%a-b"), {
            [Kind::Mark("->"), Kind::Mark("{-#"), Kind::Mark("#-}"), Kind::Percent]
        });
        assert_eq!(kinds("\"a\\zz\"")[0], Kind::Error);
        assert_eq!(kinds("é"), [Kind::Error]);
    }

    #[test]
    fn strings() {
        assert_eq!(string_value(r#""a\22\5C\n\"""#), "a\"\\\n\"");
        assert_eq!(hex_string("\"0x01fF\""), Some(vec![1, 255]));
        assert_eq!(hex_string("\"0x01f\""), None);
    }
}
