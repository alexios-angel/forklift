//! Reads command lines as lit's own shell does.
//!
//! Follows `llvm/utils/lit/lit/ShUtil.py` of LLVM 23.1.4, except that a pattern for names of
//! files, such as `*.txt`, is refused.

use std::iter::Peekable;
use std::str::Chars;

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
enum Token {
    Word(String),
    /// An operator, with the number right before it.
    Operator(&'static str, Option<u32>),
}

/// The operators, the longer ones first.
const OPERATORS: [&str; 10] = ["||", "&&", "&>", ">>", ">&", "|", "&", ";", ">", "<"];

struct Lexer<'a> {
    chars: Peekable<Chars<'a>>,
}

impl Lexer<'_> {
    fn operator(&mut self) -> Option<&'static str> {
        let rest: String = self.chars.clone().take(2).collect();
        let found = OPERATORS.into_iter().find(|operator| rest.starts_with(operator))?;
        self.chars.nth(found.len() - 1);
        Some(found)
    }
    fn token(&mut self) -> Result<Option<Token>, String> {
        while self.chars.next_if(|char| char.is_whitespace()).is_some() {}
        if self.chars.peek().is_none() {
            return Ok(None);
        }
        if let Some(operator) = self.operator() {
            return Ok(Some(Token::Operator(operator, None)));
        }
        let mut word = String::new();
        while let Some(char) = self.chars.peek().copied() {
            match char {
                '|' | '&' | ';' => break,
                '<' | '>' => {
                    // `2>` is one token.
                    let Ok(number) = word.parse() else { break };
                    let operator = self.operator().unwrap_or(">");
                    return Ok(Some(Token::Operator(operator, Some(number))));
                }
                _ if char.is_whitespace() => break,
                _ => {}
            }
            self.chars.next();
            match char {
                '\'' | '"' => self.quoted(char, &mut word)?,
                '\\' => word.extend(self.chars.next()),
                '*' | '?' => {
                    return Err(format!("patterns such as '{word}{char}' aren't supported"));
                }
                _ => word.push(char),
            }
        }
        Ok(Some(Token::Word(word)))
    }
    fn quoted(&mut self, quote: char, word: &mut String) -> Result<(), String> {
        while let Some(char) = self.chars.next() {
            if char == quote {
                return Ok(());
            }
            // Between double quotes a backslash keeps its meaning only before these.
            let special = |next: &char| matches!(next, '"' | '\\' | '$');
            let escaped =
                if quote == '"' && char == '\\' { self.chars.next_if(special) } else { None };
            word.push(escaped.unwrap_or(char));
        }
        Err(format!("missing quote character {quote}"))
    }
}

/// Reads a line.
pub fn parse(text: &str) -> Result<Line, String> {
    let mut lexer = Lexer { chars: text.chars().peekable() };
    let mut tokens = Vec::new();
    while let Some(token) = lexer.token()? {
        tokens.push(token);
    }
    let mut tokens = tokens.into_iter().peekable();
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

type Tokens = Peekable<std::vec::IntoIter<Token>>;

fn pipeline(tokens: &mut Tokens) -> Result<Vec<Command>, String> {
    let mut commands = vec![command(tokens)?];
    while tokens.next_if_eq(&Token::Operator("|", None)).is_some() {
        commands.push(command(tokens)?);
    }
    Ok(commands)
}

fn command(tokens: &mut Tokens) -> Result<Command, String> {
    let mut command = Command::default();
    let ends = |token: &Token| matches!(token, Token::Operator("|" | ";" | "&" | "||" | "&&", _));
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
    }

    #[test]
    fn refuses_what_it_does_not_know() {
        for text in ["a *.txt", "a 'b", "a |", "a & b", "a 3>b", "| a", "a >"] {
            assert!(parse(text).is_err(), "{text}");
        }
    }
}
