//! Properties: parts of an operation that MLIR keeps as numbers, texts or lists of them and not as
//! attributes. Here each is kept as the attribute that stands for it in the generic form, so that
//! nobody has to know the difference. What differs is how they are written and checked.
//!
//! The conversions and their messages follow `mlir/include/mlir/IR/Properties.td`, `EnumAttr.td` and
//! `mlir/lib/IR/ODSSupport.cpp` of LLVM 23.1.4.

use logos::Logos;

use super::Cases;
use super::tokens::Tokens;
use crate::context::Context;
use crate::data::{Attr, AttrData, Type};
use crate::dialect::Dialect;

/// What a property holds, how it is kept and how it is written.
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum Property {
    /// `int(64)` or `uint(8)`: a whole number, kept as a number of a type without a sign.
    Int {
        /// How many bits it has.
        width: u32,
        /// Whether it can be below 0.
        signed: bool,
    },
    /// `bool`: `true` or `false`.
    Bool,
    /// `string`: a text.
    String,
    /// `unit`: written as `unit` or `unit_absent`, and kept as `unit` or `false`.
    Unit,
    /// `enum(Name)`: one of an enum's numbers, or several of its bits.
    Case(Case),
    /// `option(...)`: another property or `none`, kept as an array with one item or none.
    Option {
        /// The other property.
        of: Box<Self>,
        /// Whether it is written alone. Otherwise, as `some(...)` in a declaration, it is in
        /// `some<...>`.
        bare: bool,
    },
    /// `list(...)`: any number of another property, kept as an array.
    List(Box<Self>),
    /// `numbers(64)`: whole numbers of this width, kept as `array<i64: ...>`.
    Numbers(u32),
    /// `by_hand(name)`: what a function of the dialect makes of an attribute.
    ByHand(String),
}

/// A property with the numbers of an enum.
#[derive(Clone, PartialEq, Eq, Debug, Default)]
pub struct Case {
    /// The enum's name in the declarations.
    pub of: String,
    /// `named word`: it is written as `word<...>`.
    pub named: Option<String>,
    /// `or dialect.name`: a declared attribute that holds the same is taken as well.
    pub attr: Option<(String, String)>,
    /// `in dialect.name`: it is kept as this attribute and not as a number.
    pub in_attr: bool,
}

/// Turns an attribute into what is kept for a property, or says what is wrong with it.
pub type Convert = fn(&Context, Attr) -> Result<Attr, String>;

impl Property {
    /// Reads what a declaration says about a property.
    ///
    /// # Errors
    /// What is wrong with the text.
    pub fn parse(text: &str) -> Result<Self, String> {
        let mut tokens = Tokens::new(text);
        let property = read(&mut tokens, 0)?;
        match tokens.rest() {
            "" => Ok(property),
            rest => Err(format!("unexpected '{rest}' after the kind of a property")),
        }
    }
    /// What is kept for a property that nothing was said about, where its declaration has no
    /// default. It is what C++ begins with.
    pub(crate) fn zero(&self, cx: &Context, dialect: &Dialect) -> Attr {
        match self {
            Self::Int { width, .. } => cx.int(cx.int_type(*width), 0),
            Self::Bool | Self::Unit => Attr::FALSE,
            Self::String => cx.string(""),
            Self::Case(case) => {
                case.kept(cx, dialect, cx.int(Type::I64, 0)).unwrap_or(cx.int(Type::I32, 0))
            }
            Self::Option { .. } | Self::List(_) => cx.array(&[]),
            Self::Numbers(32) => cx.i32_array(&[]),
            Self::Numbers(_) => cx.i64_array(&[]),
            Self::ByHand(_) => Attr::UNIT,
        }
    }
    /// What is kept for an attribute that `<{...}>` gives, or what is wrong with it.
    pub(crate) fn kept(
        &self,
        cx: &Context,
        dialect: &Dialect,
        given: Attr,
    ) -> Result<Attr, String> {
        match self {
            Self::Int { width, .. } => match cx.attr_data(given) {
                AttrData::Integer { .. } => {
                    let number = cx.as_i64(given).ok_or("expected at most 64 bits")?;
                    Ok(cx.int(cx.int_type(*width), number))
                }
                _ => Err("expected IntegerAttr".to_owned()),
            },
            Self::Bool if matches!(given, Attr::TRUE | Attr::FALSE) => Ok(given),
            Self::Bool => Err("expected BoolAttr".to_owned()),
            Self::String => {
                let text = cx.as_str(given).ok_or("expected StringAttr")?;
                Ok(cx.string(text))
            }
            Self::Unit => match given {
                Attr::UNIT | Attr::TRUE => Ok(Attr::UNIT),
                Attr::FALSE => Ok(Attr::FALSE),
                _ => Err("expected unit or a BoolAttr".to_owned()),
            },
            Self::Case(case) => case.kept(cx, dialect, given),
            Self::Option { of, .. } => match cx.as_array(given) {
                None => Err("expected optional properties to materialize as arrays".to_owned()),
                Some([] | [_]) => of.each_kept(cx, dialect, given),
                Some(_) => {
                    Err("expected optional properties to become 0- or 1-element arrays".to_owned())
                }
            },
            Self::List(of) => of.each_kept(cx, dialect, given),
            Self::Numbers(width) => match cx.attr_data(given) {
                AttrData::DenseArray { element, .. } if *element == cx.int_type(*width) => {
                    Ok(given)
                }
                _ => Err(format!("expected DenseI{width}ArrayAttr")),
            },
            Self::ByHand(name) => {
                let known = dialect.conversions.iter().find(|known| known.0 == name);
                let convert = known.ok_or_else(|| format!("the property '{name}' isn't known"))?.1;
                convert(cx, given)
            }
        }
    }
}

impl Property {
    /// What is kept for each item of an array.
    fn each_kept(&self, cx: &Context, dialect: &Dialect, given: Attr) -> Result<Attr, String> {
        let items = cx.as_array(given).ok_or("expected array attribute")?;
        let kept = items.iter().map(|&item| self.kept(cx, dialect, item));
        Ok(cx.array(&kept.collect::<Result<Vec<_>, _>>()?))
    }
}

impl Case {
    fn definition(&self, cx: &Context) -> Option<u32> {
        self.attr.as_ref().and_then(|(dialect, name)| cx.attr_number(dialect, name))
    }
    /// The number that an attribute stands for.
    pub(crate) fn number(&self, cx: &Context, attr: Attr) -> Option<i64> {
        match cx.attr_data(attr) {
            AttrData::Integer { value, .. } => {
                u64::try_from(value.unsigned()).ok().map(u64::cast_signed)
            }
            // A declared attribute for the same enum has the number as its only parameter.
            AttrData::Dialect { definition, params }
                if Some(*definition) == self.definition(cx) =>
            {
                params.first().and_then(|only| cx.as_i64((*only)?))
            }
            _ => None,
        }
    }
    /// What is kept for a number.
    pub(crate) fn keep(&self, cx: &Context, cases: &Cases, number: i64) -> Attr {
        match self.definition(cx).filter(|_| self.in_attr) {
            Some(definition) => {
                let params = [Some(cx.int(Type::I64, number))].into();
                cx.attr(AttrData::Dialect { definition, params })
            }
            None => cx.int(cx.int_type(cases.width), number),
        }
    }
    fn kept(&self, cx: &Context, dialect: &Dialect, given: Attr) -> Result<Attr, String> {
        let cases = dialect.cases(&self.of).ok_or("the enum isn't declared")?;
        if let Some(number) = self.number(cx, given) {
            return Ok(self.keep(cx, cases, number));
        }
        let or = self.attr.as_ref().map(|(of, name)| format!("#{of}.{name} or "));
        Err(format!("expected {}IntegerAttr storage for {}", or.unwrap_or_default(), cases.cpp))
    }
}

#[derive(Logos, Clone, Copy, PartialEq, Debug)]
#[logos(skip r"\s+")]
enum Token<'a> {
    #[token("(")]
    Open,
    #[token(")")]
    Close,
    #[regex("[A-Za-z0-9_.]+")]
    Word(&'a str),
}

/// How deep properties can be in others.
const MAX_DEPTH: usize = 20;

fn word<'a>(tokens: &mut Tokens<'a, Token<'a>>) -> Result<&'a str, String> {
    let Some(Ok(Token::Word(word))) = tokens.peek() else {
        return Err(format!(
            "expected a word before '{}' in the kind of a property",
            tokens.rest()
        ));
    };
    tokens.skip();
    Ok(word)
}

/// Reads something in parentheses.
fn inside<'a, T>(
    tokens: &mut Tokens<'a, Token<'a>>,
    read: impl FnOnce(&mut Tokens<'a, Token<'a>>) -> Result<T, String>,
) -> Result<T, String> {
    if !tokens.accept(Token::Open) {
        return Err(format!("expected '(' before '{}'", tokens.rest()));
    }
    let inner = read(tokens)?;
    if tokens.accept(Token::Close) { Ok(inner) } else { Err("expected ')'".to_owned()) }
}

fn read<'a>(tokens: &mut Tokens<'a, Token<'a>>, depth: usize) -> Result<Property, String> {
    if depth == MAX_DEPTH {
        return Err("the property is nested too deep".to_owned());
    }
    let width = |tokens: &mut Tokens<'a, Token<'a>>| {
        inside(tokens, |tokens| {
            let text = word(tokens)?;
            text.parse().map_err(|_| format!("'{text}' is not a number of bits"))
        })
    };
    let other =
        |tokens: &mut Tokens<'a, Token<'a>>| inside(tokens, |t| read(t, depth + 1)).map(Box::new);
    Ok(match word(tokens)? {
        "int" => Property::Int { width: width(tokens)?, signed: true },
        "uint" => Property::Int { width: width(tokens)?, signed: false },
        "bool" => Property::Bool,
        "string" => Property::String,
        "unit" => Property::Unit,
        "enum" => Property::Case(read_case(tokens)?),
        "option" => Property::Option { of: other(tokens)?, bare: true },
        "some" => Property::Option { of: other(tokens)?, bare: false },
        "list" => Property::List(other(tokens)?),
        "numbers" => Property::Numbers(width(tokens)?),
        "by_hand" => Property::ByHand(inside(tokens, word)?.to_owned()),
        other => return Err(format!("unknown kind of property '{other}'")),
    })
}

/// Reads `(Name)`, and then `named word`, `or dialect.name` or `in dialect.name`.
fn read_case<'a>(tokens: &mut Tokens<'a, Token<'a>>) -> Result<Case, String> {
    let mut case = Case { of: inside(tokens, word)?.to_owned(), ..Case::default() };
    while let Some(Ok(Token::Word(what))) = tokens.peek() {
        tokens.skip();
        let text = word(tokens)?;
        if what == "named" {
            case.named = Some(text.to_owned());
            continue;
        }
        let (dialect, name) = text.split_once('.').ok_or("expected dialect.name")?;
        case.attr = Some((dialect.to_owned(), name.to_owned()));
        case.in_attr = match what {
            "or" => false,
            "in" => true,
            _ => return Err(format!("unknown word '{what}' after an enum")),
        };
    }
    Ok(case)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::text::parse_attr;

    #[test]
    fn reads_kinds() {
        let int = Property::Int { width: 64, signed: true };
        let bare = |of, bare| Property::Option { of: Box::new(of), bare };
        for (text, kind) in [
            ("int(64)", int.clone()),
            ("some(option(int(64)))", bare(bare(int.clone(), true), false)),
            ("list(uint(8))", Property::List(Box::new(Property::Int { width: 8, signed: false }))),
            (
                "enum(Way) named way in t.way",
                Property::Case(Case {
                    of: "Way".into(),
                    named: Some("way".into()),
                    attr: Some(("t".into(), "way".into())),
                    in_attr: true,
                }),
            ),
        ] {
            assert_eq!(Property::parse(text), Ok(kind), "{text}");
        }
        for (text, error) in [
            ("number", "unknown kind of property 'number'"),
            ("int(x)", "'x' is not a number of bits"),
            ("list(bool", "expected ')'"),
            ("bool bool", "unexpected 'bool' after the kind of a property"),
            ("enum(Way) at t.way", "unknown word 'at' after an enum"),
        ] {
            assert_eq!(Property::parse(text), Err(error.to_owned()));
        }
        assert!(Property::parse(&"list(".repeat(100_000)).is_err());
    }

    #[test]
    fn keeps_what_the_attribute_says() {
        let cx = Context::new(Vec::new());
        let dialect = Dialect::default();
        let kept = |kind: &str, given: &str| {
            let given = parse_attr(&cx, given).expect("an attribute");
            let kind = Property::parse(kind).expect("a kind");
            kind.kept(&cx, &dialect, given).map(|kept| cx.show_attr(kept))
        };
        for (kind, given, wanted) in [
            // A number gets the type of the property, whatever it had.
            ("int(64)", "7 : i32", "7 : i64"),
            ("uint(8)", "255 : i32", "-1 : i8"),
            ("unit", "true", "unit"),
            ("some(option(int(8)))", "[[3]]", "[[3 : i8]]"),
            ("list(unit)", "[unit, false]", "[unit, false]"),
            ("numbers(32)", "array<i32: 1>", "array<i32: 1>"),
        ] {
            assert_eq!(kept(kind, given), Ok(wanted.to_owned()));
        }
        for (kind, given, error) in [
            ("int(64)", "\"a\"", "expected IntegerAttr"),
            ("bool", "1", "expected BoolAttr"),
            ("string", "1", "expected StringAttr"),
            ("numbers(64)", "array<i32: 1>", "expected DenseI64ArrayAttr"),
            ("option(bool)", "true", "expected optional properties to materialize as arrays"),
            ("list(string)", "[\"a\", 1]", "expected StringAttr"),
        ] {
            assert_eq!(kept(kind, given), Err(error.to_owned()));
        }
    }
}
