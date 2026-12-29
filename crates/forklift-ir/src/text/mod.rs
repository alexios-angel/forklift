//! Reading and writing MLIR's text.

mod affine;
pub(crate) mod alias;
mod dense;
mod format;
mod lex;
mod lists;
mod names;
mod ops;
mod print;
mod read;

pub use format::FormatState;
pub use lex::{Kind, Token};
pub use lists::{Assignments, IndexList};
pub use names::{GiveName, Named};
pub use ops::{Argument, Mark, OpReader, Operand, ParsedOp, parse, parse_file};
pub(crate) use print::show_op;
pub use print::{PrintOptions, Printer, TypeSuffix, print_op, print_part};
pub use read::{Brackets, MAX_DEPTH, Reader, parse_attr, parse_type, token_end};

/// Private characters that stand for bytes which aren't UTF-8, as Python's `surrogateescape` does.
/// MLIR's strings hold any bytes, and ours have to be text.
const FIRST_BYTE: u32 = 0x10_FF80;

fn push_bytes(out: &mut String, bytes: &[u8]) {
    let codes = bytes.iter().map(|&byte| FIRST_BYTE + u32::from(byte) - 0x80);
    out.extend(codes.filter_map(char::from_u32));
}

/// Any bytes as text, so that [`text_to_bytes`] gives the same bytes again.
#[must_use]
pub fn bytes_to_text(bytes: &[u8]) -> String {
    let mut out = String::with_capacity(bytes.len());
    for chunk in bytes.utf8_chunks() {
        let mut rest = chunk.valid();
        // The private characters stand for other bytes here, so they are taken apart too.
        while let Some(at) = rest.find(|c| u32::from(c) >= FIRST_BYTE) {
            out.push_str(&rest[..at]);
            push_bytes(&mut out, &rest.as_bytes()[at..at + 4]);
            rest = &rest[at + 4..];
        }
        out.push_str(rest);
        push_bytes(&mut out, chunk.invalid());
    }
    out
}

/// The bytes that a text stands for.
#[must_use]
pub fn text_to_bytes(text: &str) -> Vec<u8> {
    let mut out = Vec::with_capacity(text.len());
    for c in text.chars() {
        match u32::from(c).checked_sub(FIRST_BYTE).and_then(|byte| u8::try_from(byte).ok()) {
            Some(byte) => out.push(byte + 0x80),
            None => out.extend(c.encode_utf8(&mut [0; 4]).as_bytes()),
        }
    }
    out
}

/// Whether a name can be written without quotes.
#[must_use]
pub fn is_bare_identifier(name: &str) -> bool {
    let mut bytes = name.bytes();
    bytes.next().is_some_and(|first| first.is_ascii_alphabetic() || first == b'_')
        && bytes.all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'_' | b'$' | b'.'))
}

/// Writes a text in quotes. What can't be printed becomes `\` and two hexadecimal digits.
pub fn write_quoted(out: &mut String, text: &str) {
    use std::fmt::Write as _;
    out.push('"');
    for byte in text_to_bytes(text) {
        match byte {
            b'\\' => out.push_str("\\\\"),
            b' '..=b'~' if byte != b'"' => out.push(char::from(byte)),
            _ => {
                let _ = write!(out, "\\{byte:02X}");
            }
        }
    }
    out.push('"');
}

/// Writes a name, in quotes if it needs them.
pub fn write_name(out: &mut String, name: &str) {
    if is_bare_identifier(name) { out.push_str(name) } else { write_quoted(out, name) }
}

/// Makes a name out of any text: letters, digits and the given marks stay.
fn sanitized(name: &str, marks: &str) -> String {
    use std::fmt::Write as _;
    let valid = |byte: u8| byte.is_ascii_alphanumeric() || marks.as_bytes().contains(&byte);
    let bytes = text_to_bytes(name);
    let mut out = String::with_capacity(name.len() + 1);
    // A digit at the start could be taken for a number that the printer gave.
    if bytes.first().is_some_and(|&b| b.is_ascii_digit() || (!valid(b) && b != b' ')) {
        out.push('_');
    }
    for byte in bytes {
        match byte {
            b' ' => out.push('_'),
            _ if valid(byte) => out.push(char::from(byte)),
            _ => {
                let _ = write!(out, "{byte:X}");
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn any_bytes_survive() {
        for bytes in [&b"plain"[..], b"\xff\x80a", "é\u{10FFFF}".as_bytes(), b"\xf4\x8f\xbf"] {
            assert_eq!(text_to_bytes(&bytes_to_text(bytes)), bytes);
        }
        let mut out = String::new();
        write_quoted(&mut out, &bytes_to_text(b"a\"\\\n\xff"));
        assert_eq!(out, r#""a\22\\\0A\FF""#);
    }
}
