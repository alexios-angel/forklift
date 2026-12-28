//! Reads command lines as lit's own shell does.
//!
//! Follows `llvm/utils/lit/lit/ShUtil.py` of LLVM 23.1.4, except that a pattern for names of
//! files, such as `*.txt`, is refused.

use std::iter::Peekable;

use logos::Logos;

/// A whole line: pipelines with what joins them.
#[derive(Debug, PartialEq)]
pub struct Line {
    pub first: Vec<Command>,
    pub rest: Vec<(Join, Vec<Command>)>,
}

/// When the next pipeline runs.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Join {
    Always,
    IfGood,
    IfBad,
}

/// One program with its arguments.
#[derive(Debug, Default, PartialEq)]
pub struct Command {
    pub words: Vec<String>,
    pub redirects: Vec<Redirect>,
}

/// Where a stream goes to or comes from.
#[derive(Debug, PartialEq)]
pub enum Redirect {
    Input(String),
    /// A file for the output, for the errors or for both; whether to add to its end.
    Output {
        stream: Stream,
        path: String,
        append: bool,
    },
    /// The errors go where the output goes.
    ErrorsToOutput,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Stream {
    Output,
    Errors,
    Both,
}

#[derive(Debug, PartialEq)]
enum Token<'a> {
    Word(String),
    /// An operator, with the number right before it.
    Operator(&'a str, Option<u32>),
}

/// What a line is made of. Pieces with no blank between them make one word.
#[derive(Logos, Debug)]
enum Piece<'a> {
    #[regex(r"\s+")]
    Blank,
    #[regex(r"\|\||&&|&>|>>|>&|[|&;<>]")]
    Operator(&'a str),
    /// Such as `2>`.
    #[regex(r"[0-9]+(<|>|>>|>&)")]
    Numbered(&'a str),
    /// A backslash keeps the next letter as it is.
    #[regex(r"\\.?", |piece| &piece.slice()[1..])]
    #[regex(r"'[^']*'", |piece| inside(piece.slice()))]
    #[regex(r#"[^\s|&;<>'"\\*?]+"#)]
    Plain(&'a str),
    #[regex(r#""([^"\\]|\\.)*""#, |piece| inside(piece.slice()))]
    Quoted(&'a str),
    #[regex(r"[*?]")]
    Pattern(&'a str),
}

fn inside(quoted: &str) -> &str {
    &quoted[1..quoted.len() - 1]
}

fn tokens(text: &str) -> Result<Vec<Token<'_>>, String> {
    let mut all = Vec::new();
    let mut word: Option<String> = None;
    for (piece, at) in Piece::lexer(text).spanned() {
        match piece.map_err(|()| format!("a quote isn't closed: {}", &text[at]))? {
            Piece::Blank => all.extend(word.take().map(Token::Word)),
            Piece::Operator(operator) => {
                all.extend(word.take().map(Token::Word));
                all.push(Token::Operator(operator, None));
            }
            Piece::Numbered(piece) => {
                let (digits, operator) = piece.split_at(piece.find(['<', '>']).unwrap_or(0));
                let number = digits.parse().map_err(|_| format!("'{piece}' isn't supported"))?;
                // After the start of a word, the number belongs to the word.
                let stream = word.is_none().then_some(number);
                all.extend(word.take().map(|word| Token::Word(word + digits)));
                all.push(Token::Operator(operator, stream));
            }
            Piece::Plain(piece) => word.get_or_insert_default().push_str(piece),
            Piece::Quoted(piece) => word.get_or_insert_default().push_str(&unescape(piece)),
            Piece::Pattern(sign) => return Err(format!("patterns with '{sign}' aren't supported")),
        }
    }
    all.extend(word.map(Token::Word));
    Ok(all)
}

/// Between double quotes a backslash keeps its meaning only before some letters.
fn unescape(text: &str) -> String {
    let mut out = String::new();
    let mut chars = text.chars().peekable();
    while let Some(char) = chars.next() {
        let special = |next: &char| matches!(next, '"' | '\\' | '$');
        let escaped = if char == '\\' { chars.next_if(special) } else { None };
        out.push(escaped.unwrap_or(char));
    }
    out
}

/// Reads a line.
pub fn parse(text: &str) -> Result<Line, String> {
    let mut tokens = tokens(text)?.into_iter().peekable();
    let first = pipeline(&mut tokens)?;
    let mut rest = Vec::new();
    while let Some(token) = tokens.next() {
        let join = match token {
            Token::Operator("&&", _) => Join::IfGood,
            Token::Operator("||", _) => Join::IfBad,
            Token::Operator(";", _) => Join::Always,
            token => return Err(format!("unsupported shell operator: {token:?}")),
        };
        rest.push((join, pipeline(&mut tokens)?));
    }
    Ok(Line { first, rest })
}

type Tokens<'a> = Peekable<std::vec::IntoIter<Token<'a>>>;

fn pipeline(tokens: &mut Tokens<'_>) -> Result<Vec<Command>, String> {
    let mut commands = vec![command(tokens)?];
    while tokens.next_if_eq(&Token::Operator("|", None)).is_some() {
        commands.push(command(tokens)?);
    }
    Ok(commands)
}

fn command(tokens: &mut Tokens<'_>) -> Result<Command, String> {
    let mut command = Command::default();
    let ends =
        |token: &Token<'_>| matches!(token, Token::Operator("|" | ";" | "&" | "||" | "&&", _));
    while let Some(token) = tokens.next_if(|token| !ends(token)) {
        let (operator, number) = match token {
            Token::Word(word) => {
                command.words.push(word);
                continue;
            }
            Token::Operator(operator, number) => (operator, number),
        };
        let Some(Token::Word(path)) = tokens.next() else {
            return Err(format!("syntax error near token '{operator}'"));
        };
        command.redirects.push(redirect(operator, number, path)?);
    }
    if command.words.is_empty() {
        return Err("empty command!".to_owned());
    }
    Ok(command)
}

fn redirect(operator: &str, number: Option<u32>, path: String) -> Result<Redirect, String> {
    let (stream, append) = match (operator, number) {
        ("<", None) => return Ok(Redirect::Input(path)),
        (">&", Some(2)) if path == "1" => return Ok(Redirect::ErrorsToOutput),
        (">" | ">>", None) => (Stream::Output, operator == ">>"),
        (">" | ">>", Some(2)) => (Stream::Errors, operator == ">>"),
        (">&" | "&>", None) => (Stream::Both, false),
        _ => {
            let number = number.map_or(String::new(), |number| number.to_string());
            return Err(format!("unsupported redirect: '{number}{operator}{path}'"));
        }
    };
    Ok(Redirect::Output { stream, path, append })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_a_line() {
        let line =
            parse(r#"not a -x='b c' "d\"\e" <in 2>&1 | f\ g '' > out && h || i; j"#).unwrap();
        assert_eq!(line.first[0].words, ["not", "a", "-x=b c", "d\"\\e"]);
        let input = Redirect::Input("in".to_owned());
        assert_eq!(line.first[0].redirects, [input, Redirect::ErrorsToOutput]);
        assert_eq!(line.first[1].words, ["f g", ""]);
        let joins: Vec<_> = line.rest.iter().map(|(join, _)| *join).collect();
        assert_eq!(joins, [Join::IfGood, Join::IfBad, Join::Always]);
    }

    #[test]
    fn adds_to_the_end_of_a_file() {
        let redirects = |text| parse(text).unwrap().first.remove(0).redirects;
        let file = |stream, append| Redirect::Output { stream, path: "f".to_owned(), append };
        assert_eq!(
            redirects("a >f 2>>f"),
            [file(Stream::Output, false), file(Stream::Errors, true)]
        );
        assert_eq!(
            redirects("a >>f 2>f"),
            [file(Stream::Output, true), file(Stream::Errors, false)]
        );
        // The number belongs to a word here.
        let command = parse("a b2>f 'c'2>f").unwrap().first.remove(0);
        assert_eq!(command.words, ["a", "b2", "c2"]);
        assert_eq!(command.redirects, [file(Stream::Output, false), file(Stream::Output, false)]);
    }

    #[test]
    fn refuses_what_it_does_not_know() {
        for text in ["a *.txt", "a 'b", "a |", "a & b", "a 3>b", "| a", "a >"] {
            assert!(parse(text).is_err(), "{text}");
        }
    }
}
