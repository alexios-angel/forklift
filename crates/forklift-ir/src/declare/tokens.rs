//! The tokens of the small languages that declarations are written in: conditions and formats.

use std::iter::Peekable;

use logos::{Logos, SpannedIter};

/// Tokens, the next of which can be looked at before it is taken.
pub(super) struct Tokens<'a, T: Logos<'a>> {
    text: &'a str,
    next: Peekable<SpannedIter<'a, T>>,
}

impl<'a, T> Tokens<'a, T>
where
    T: Logos<'a, Source = str, Error = (), Extras = ()> + Copy + PartialEq,
{
    pub(super) fn new(text: &'a str) -> Self {
        Self { text, next: T::lexer(text).spanned().peekable() }
    }
    /// The next token. It is an error if there is something else.
    pub(super) fn peek(&mut self) -> Option<Result<T, ()>> {
        self.next.peek().map(|next| next.0)
    }
    /// Goes on to the token after the next one.
    pub(super) fn skip(&mut self) {
        self.next.next();
    }
    /// Takes a token if it is the next one.
    pub(super) fn accept(&mut self, token: T) -> bool {
        self.next.next_if(|next| next.0 == Ok(token)).is_some()
    }
    /// The text from the next token on.
    pub(super) fn rest(&mut self) -> &'a str {
        let start = self.next.peek().map_or(self.text.len(), |next| next.1.start);
        &self.text[start..]
    }
}
