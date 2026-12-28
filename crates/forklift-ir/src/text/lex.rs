//! Cuts MLIR's text into tokens, by the rules of `mlir/lib/AsmParser/Lexer.cpp` in LLVM 23.1.4.
//!
//! The patterns below are all there is to the lexer: `logos` turns them into one state machine. The
//! longest match wins, and a word in full wins over a pattern.

use std::ops::Range;

use logos::Logos;

use super::bytes_to_text;

/// What a token is.
#[derive(Logos, Clone, Copy, PartialEq, Eq, Debug)]
#[logos(lifetime = none)]
#[logos(skip r"[ \t\n\r\x00]+")]
#[logos(skip(r"//[^\n\r]*", allow_greedy = true))]
#[logos(subpattern name = r"[A-Za-z_][A-Za-z0-9_$.]*")]
// What comes after `%`, `^`, `#` and `!`.
#[logos(subpattern label = r"([0-9]+|[A-Za-z$._-][A-Za-z0-9$._-]*)")]
// A string without the quote that ends it.
#[logos(subpattern string = r#""([^"\\\n\x0B\x0C]|\\["\\nt]|\\[0-9A-Fa-f][0-9A-Fa-f])*"#)]
pub enum Kind {
    /// A name that isn't a keyword.
    #[regex("(?&name)")]
    Word,
    /// A word that the grammar uses, such as `memref`.
    #[token("affine_map")]
    #[token("affine_set")]
    #[token("array")]
    #[token("attributes")]
    #[token("bf16")]
    #[token("ceildiv")]
    #[token("complex")]
    #[token("dense")]
    #[token("dense_resource")]
    #[token("distinct")]
    #[token("f128")]
    #[token("f16")]
    #[token("f32")]
    #[token("f4E2M1FN")]
    #[token("f64")]
    #[token("f6E2M3FN")]
    #[token("f6E3M2FN")]
    #[token("f80")]
    #[token("f8E3M4")]
    #[token("f8E4M3")]
    #[token("f8E4M3B11FNUZ")]
    #[token("f8E4M3FN")]
    #[token("f8E4M3FNUZ")]
    #[token("f8E5M2")]
    #[token("f8E5M2FNUZ")]
    #[token("f8E8M0FNU")]
    #[token("false")]
    #[token("floordiv")]
    #[token("for")]
    #[token("func")]
    #[token("index")]
    #[token("loc")]
    #[token("max")]
    #[token("memref")]
    #[token("min")]
    #[token("mod")]
    #[token("none")]
    #[token("offset")]
    #[token("size")]
    #[token("sparse")]
    #[token("step")]
    #[token("strided")]
    #[token("symbol")]
    #[token("tensor")]
    #[token("tf32")]
    #[token("to")]
    #[token("token")]
    #[token("true")]
    #[token("tuple")]
    #[token("type")]
    #[token("unit")]
    #[token("vector")]
    Keyword,
    /// `i32`, `si8` and `ui8`.
    #[regex("[su]?i[0-9]+")]
    IntType,
    /// Digits, or `0x` and hexadecimal digits.
    #[regex("[0-9]+")]
    #[regex("0x[0-9A-Fa-f]+")]
    Integer,
    /// A number with a dot.
    #[regex(r"[0-9]+\.[0-9]*([eE][+-]?[0-9]+)?")]
    Float,
    /// Text in quotes.
    #[regex(r#"(?&string)""#)]
    String,
    /// `%name`
    #[regex("%(?&label)")]
    Percent,
    /// `^name`
    #[regex(r"\^(?&label)")]
    Caret,
    /// `#name`
    #[regex("#(?&label)")]
    Hash,
    /// `!name`
    #[regex("!(?&label)")]
    Exclamation,
    /// `@name` or `@"name"`
    #[regex("@(?&name)")]
    #[regex(r#"@(?&string)""#)]
    At,
    /// Punctuation. The text says which.
    #[token("{-#", |_| "{-#")]
    #[token("#-}", |_| "#-}")]
    #[token("->", |_| "->")]
    #[token("...", |_| "...")]
    #[token(":", |_| ":")]
    #[token(",", |_| ",")]
    #[token("(", |_| "(")]
    #[token(")", |_| ")")]
    #[token("{", |_| "{")]
    #[token("}", |_| "}")]
    #[token("[", |_| "[")]
    #[token("]", |_| "]")]
    #[token("<", |_| "<")]
    #[token(">", |_| ">")]
    #[token("=", |_| "=")]
    #[token("+", |_| "+")]
    #[token("*", |_| "*")]
    #[token("-", |_| "-")]
    #[token("?", |_| "?")]
    #[token("|", |_| "|")]
    #[token("/", |_| "/")]
    Mark(&'static str),
    /// The end of the text.
    End,
    /// What isn't a token. The message is in [`Lexer::error`].
    #[regex("@?(?&string)")]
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

/// Goes through a text.
pub(super) struct Lexer<'a> {
    pub(super) text: &'a str,
    tokens: logos::Lexer<'a, Kind>,
    /// The place and the message of the last [`Kind::Error`].
    pub(super) error: Option<(usize, &'static str)>,
}

impl<'a> Lexer<'a> {
    /// Begins at a place in the text.
    pub(super) fn new(text: &'a str, at: usize) -> Self {
        let mut tokens = Kind::lexer(text);
        tokens.bump(at);
        Self { text, tokens, error: None }
    }
    pub(super) fn next(&mut self) -> Token {
        let kind = match self.tokens.next() {
            Some(kind) => kind.unwrap_or(Kind::Error),
            None => Kind::End,
        };
        let Range { start, end } = self.tokens.span();
        if kind == Kind::Error {
            self.error = Some(problem(self.text, start, end));
        }
        Token { kind, start, end }
    }
}

/// Why a `<...>` has no end.
pub(super) struct NoEnd {
    /// The bracket without a partner, or a quote that begins no string.
    pub(super) open: char,
    /// Where the last string in it begins.
    pub(super) string: Option<usize>,
}

/// The end of the `<...>` that begins at a place. All brackets in it have to match. An arrow is no
/// bracket, and in a string nothing is.
pub(super) fn group_end(text: &str, start: usize) -> Result<usize, NoEnd> {
    let bytes = text.as_bytes();
    let (mut open, mut string) = (vec!['<'], None);
    let mut at = start + 1;
    while let Some(&last) = open.last() {
        let byte = bytes.get(at).copied().unwrap_or(0);
        at += 1;
        match (last, byte) {
            (_, b'<' | b'[' | b'(' | b'{') => open.push(char::from(byte)),
            ('<', b'>') | ('[', b']') | ('(', b')') | ('{', b'}') => drop(open.pop()),
            (_, b'>' | b']' | b')' | b'}' | 0) => return Err(NoEnd { open: last, string }),
            (_, b'-') if bytes.get(at) == Some(&b'>') => at += 1,
            (_, b'"') => {
                string = Some(at - 1);
                at = string_end(text, at - 1).ok_or(NoEnd { open: '"', string })?;
            }
            _ => {}
        }
    }
    Ok(at)
}

/// The end of the string that begins at a place, if one does.
fn string_end(text: &str, start: usize) -> Option<usize> {
    let token = Lexer::new(text, start).next();
    (token.kind == Kind::String).then_some(token.end)
}

/// What is wrong with a piece of the text that isn't a token, and where.
fn problem(text: &str, start: usize, end: usize) -> (usize, &'static str) {
    let piece = &text[start..];
    let is_string = piece.strip_prefix('@').unwrap_or(piece).starts_with('"');
    match piece.as_bytes()[0] {
        _ if is_string && text[end..].starts_with('\\') => {
            (end, "unknown escape in string literal")
        }
        _ if is_string => (end, "expected '\"' in string literal"),
        b'@' => (start + 1, "@ identifier expected to start with letter or '_'"),
        b'#' => (start, "invalid attribute name"),
        b'%' => (start, "invalid SSA name"),
        b'^' => (start, "invalid block name"),
        b'!' => (start, "invalid type identifier"),
        b'.' => (start + 1, "expected three consecutive dots for an ellipsis"),
        _ => (start, "unexpected character"),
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
    fn errors() {
        let error = |text: &str| {
            let mut lexer = Lexer::new(text, 0);
            while lexer.next().kind != Kind::Error {}
            lexer.error.unwrap()
        };
        assert_eq!(error("a \"b\\z\""), (4, "unknown escape in string literal"));
        assert_eq!(error("@\"b\n\""), (3, "expected '\"' in string literal"));
        assert_eq!(error("\"b"), (2, "expected '\"' in string literal"));
        assert_eq!(error("@@\""), (1, "@ identifier expected to start with letter or '_'"));
        assert_eq!(error("a #"), (2, "invalid attribute name"));
        assert_eq!(error("% a"), (0, "invalid SSA name"));
        assert_eq!(error("^+"), (0, "invalid block name"));
        assert_eq!(error("!"), (0, "invalid type identifier"));
        assert_eq!(error(".."), (1, "expected three consecutive dots for an ellipsis"));
        assert_eq!(error("é"), (0, "unexpected character"));
    }

    #[test]
    fn strings() {
        assert_eq!(string_value(r#""a\22\5C\n\"""#), "a\"\\\n\"");
        assert_eq!(hex_string("\"0x01fF\""), Some(vec![1, 255]));
        assert_eq!(hex_string("\"0x01f\""), None);
    }
}
