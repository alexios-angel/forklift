//! Assembly formats: how a declared operation, type or attribute is written, such as
//! ``$lhs `,` $rhs attr-dict `:` type($result)``.
//!
//! The language is that of MLIR's `assemblyFormat`, and what a format has to have follows
//! `mlir/tools/mlir-tblgen/OpFormatGen.cpp` of LLVM 23.1.4.

use logos::Logos;

use super::tokens::Tokens;
use super::{Count, Derived, Rule, Shape};
use crate::dialect::Trait;

/// A part of a format. The numbers are places in the declaration's lists.
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum Element {
    /// Text that stands there.
    Literal(String),
    /// A space, or with `false` no space where there would be one.
    Space(bool),
    /// The end of a line.
    NewLine,
    /// An attribute, or a parameter of a type or attribute.
    Attr(usize),
    /// Operands.
    Operand(usize),
    /// Results, which only their types stand for.
    Result(usize),
    /// Regions.
    Region(usize),
    /// Blocks to jump to.
    Successor(usize),
    /// The attributes that nothing else writes, perhaps after `attributes`.
    AttrDict {
        /// Whether `attributes` is before them.
        keyword: bool,
    },
    /// The properties that nothing else writes.
    PropDict,
    /// All operands.
    Operands,
    /// All results.
    Results,
    /// All regions.
    Regions,
    /// All blocks to jump to.
    Successors,
    /// The types of something.
    Type(Box<Element>),
    /// `(types) -> types`
    FunctionType(Box<Element>, Box<Element>),
    /// Something that has its dialect's name before it even where that is known.
    Qualified(Box<Element>),
    /// Something written elsewhere that a custom part looks at.
    Ref(Box<Element>),
    /// A part that is written by hand, with what it reads.
    Custom(String, Vec<Element>),
    /// Text for a custom part.
    Text(String),
    /// All parameters, with commas between them.
    Params,
    /// Parameters as `name = value`, in any order.
    Struct(Vec<Element>),
    /// Parts that are there or not together.
    Group(Group),
    /// Clauses in any order, each after a word of its own.
    Clauses(Vec<(String, Vec<Element>)>),
}

/// Parts that are there or not together: `(then^ ...)? ` or `(then) : (otherwise)?`.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Group {
    /// What is there.
    pub then: Vec<Element>,
    /// What is there instead.
    pub otherwise: Vec<Element>,
    /// What decides: `then` is there if this is.
    pub anchor: Box<Element>,
    /// Whether the anchor stands in `otherwise`, so that `then` is there if it isn't.
    pub inverted: bool,
}

impl Group {
    /// The parts of `then` or `otherwise` after the spaces, which a reader skips.
    pub(crate) fn to_read(parts: &[Element]) -> &[Element] {
        let spaces = parts.iter().take_while(|part| matches!(part, Element::Space(_))).count();
        &parts[spaces..]
    }
}

/// Where a reader gets the types of operands or results from.
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum TypeSource {
    /// They are written.
    Written,
    /// There is only one such type, and this is its text.
    Only(String),
    /// They follow from the types of an operand, result or attribute.
    From(Element, Derived),
    /// The operation works them out from the rest.
    Inferred,
}

/// A format, and where each type comes from.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Format {
    /// The parts.
    pub elements: Vec<Element>,
    /// For each of the operand slots.
    pub operand_types: Vec<TypeSource>,
    /// For each of the result slots.
    pub result_types: Vec<TypeSource>,
    /// What the format mentions, in order.
    seen: Vec<Element>,
}

impl Format {
    /// Reads the format of an operation.
    ///
    /// # Errors
    /// What is wrong with it.
    pub fn new(text: &str, shape: &Shape) -> Result<Self, String> {
        let elements = parse(text, &|name| shape.element(name))?;
        let mut seen = Vec::new();
        elements.iter().for_each(|element| collect(element, &mut seen));
        let mut format =
            Self { elements, operand_types: Vec::new(), result_types: Vec::new(), seen };
        if !format.seen.iter().any(|part| matches!(part, Element::AttrDict { .. })) {
            return Err("'attr-dict' directive not found in custom assembly format".to_owned());
        }
        format.result_types = format.result_sources(shape)?;
        format.operand_types = format.operand_sources(shape)?;
        format.has_all_parts(shape)?;
        Ok(format)
    }
    /// Whether the format writes something, perhaps inside a group.
    #[must_use]
    pub fn has(&self, element: &Element) -> bool {
        self.seen.contains(element)
    }
    fn has_type(&self, element: &Element) -> bool {
        self.has(&Element::Type(Box::new(element.clone())))
    }
    /// Whether the types of all operands are written in one place.
    #[must_use]
    pub fn has_all_operand_types(&self) -> bool {
        self.has_type(&Element::Operands)
    }
    /// Whether the types of all results are written in one place.
    #[must_use]
    pub fn has_all_result_types(&self) -> bool {
        self.has_type(&Element::Results)
    }
    fn result_sources(&self, shape: &Shape) -> Result<Vec<TypeSource>, String> {
        let written = |at| self.has_type(&Element::Result(at));
        let all_written = self.has_all_result_types();
        let none_written = !all_written && !(0..shape.results.len()).any(written);
        if none_written && shape.has_interface("InferTypeOpInterface") {
            return Ok(vec![TypeSource::Inferred; shape.results.len()]);
        }
        let one = |(at, slot): (usize, &super::Slot)| {
            if all_written || written(at) {
                return Ok(TypeSource::Written);
            }
            let only = slot.constraint.only_type.clone().filter(|_| slot.count == Count::One);
            self.follows(shape, &Element::Result(at), &slot.name)
                .or(only.map(TypeSource::Only))
                .ok_or_else(|| no_type("result", at, &slot.name))
        };
        shape.results.iter().enumerate().map(one).collect()
    }
    fn operand_sources(&self, shape: &Shape) -> Result<Vec<TypeSource>, String> {
        let all_operands = self.has(&Element::Operands);
        let one = |(at, slot): (usize, &super::Slot)| {
            if self.has_all_operand_types() || self.has_type(&Element::Operand(at)) {
                return Ok(TypeSource::Written);
            }
            let is_known = slot.count == Count::One || !all_operands;
            let only = slot.constraint.only_type.clone().filter(|_| is_known);
            self.follows(shape, &Element::Operand(at), &slot.name)
                .or(only.map(TypeSource::Only))
                .ok_or_else(|| no_type("operand", at, &slot.name))
        };
        shape.operands.iter().enumerate().map(one).collect()
    }
    /// Finds a rule that gives a type from one that is written. The last one counts.
    fn follows(&self, shape: &Shape, element: &Element, name: &str) -> Option<TypeSource> {
        let is_known = |other: &Element| match other {
            Element::Attr(_) => self.has(other),
            _ => self.has_type(other),
        };
        let same = |other| TypeSource::From(other, Derived::Same);
        let by_rule = |rule: &Rule| match rule {
            Rule::SameTypes(names) if names.iter().any(|other| other == name) => {
                let others = names.iter().filter(|other| *other != name);
                others.filter_map(|other| shape.element(other)).rfind(is_known).map(same)
            }
            Rule::TypesFollow { from, to, by, .. } if to == name => {
                let from = shape.element(from).filter(is_known)?;
                Some(TypeSource::From(from, *by))
            }
            Rule::Trait(Trait::SameTypeOperands) if matches!(element, Element::Operand(_)) => {
                (0..shape.operands.len()).map(Element::Operand).find(is_known).map(same)
            }
            Rule::Trait(Trait::SameOperandsAndResultType) => {
                let operands = (0..shape.operands.len()).map(Element::Operand);
                let results = (0..shape.results.len()).map(Element::Result);
                operands.chain(results).find(is_known).map(same)
            }
            _ => None,
        };
        shape.rules.iter().rev().find_map(by_rule)
    }
    /// Checks that nothing is left out that can't be known.
    fn has_all_parts(&self, shape: &Shape) -> Result<(), String> {
        let missing = |kind: &str, all: &Element, count, one: fn(usize) -> Element| {
            let at = (0..count).find(|&at| !self.has(all) && !self.has(&one(at)))?;
            Some(format!("{kind} #{at} is not in the format"))
        };
        let operands =
            missing("operand", &Element::Operands, shape.operands.len(), Element::Operand);
        let regions = missing("region", &Element::Regions, shape.regions.len(), Element::Region);
        let blocks = shape.successors.len();
        let successors = missing("successor", &Element::Successors, blocks, Element::Successor);
        operands.or(regions).or(successors).map_or(Ok(()), Err)
    }
}

fn no_type(kind: &str, at: usize, name: &str) -> String {
    format!(
        "type of {kind} #{at}, named '{name}', is not buildable and a buildable type cannot be \
         inferred"
    )
}

impl Shape {
    /// Finds what a name in a format stands for.
    fn element(&self, name: &str) -> Option<Element> {
        let attr = self.attrs.iter().position(|slot| slot.name == name).map(Element::Attr);
        attr.or_else(|| {
            self.operands.iter().position(|slot| slot.name == name).map(Element::Operand)
        })
        .or_else(|| self.results.iter().position(|slot| slot.name == name).map(Element::Result))
        .or_else(|| self.regions.iter().position(|slot| slot.name == name).map(Element::Region))
        .or_else(|| {
            self.successors.iter().position(|slot| slot.name == name).map(Element::Successor)
        })
    }
}

/// Lists all that an element writes.
fn collect(element: &Element, seen: &mut Vec<Element>) {
    let all = |parts: &[Element], seen: &mut Vec<Element>| {
        parts.iter().for_each(|part| collect(part, seen));
    };
    match element {
        // What is only looked at is written elsewhere.
        Element::Literal(_) | Element::Space(_) | Element::NewLine | Element::Ref(_) => {}
        Element::Qualified(inner) => collect(inner, seen),
        Element::FunctionType(inputs, results) => {
            seen.push(Element::Type(inputs.clone()));
            seen.push(Element::Type(results.clone()));
        }
        Element::Custom(_, parts) | Element::Struct(parts) => all(parts, seen),
        Element::Group(group) => {
            all(&group.then, seen);
            all(&group.otherwise, seen);
        }
        Element::Clauses(clauses) => clauses.iter().for_each(|clause| all(&clause.1, seen)),
        other => seen.push(other.clone()),
    }
}

/// Reads a format. `find` tells what a name stands for.
pub(crate) fn parse(
    text: &str,
    find: &dyn Fn(&str) -> Option<Element>,
) -> Result<Vec<Element>, String> {
    let mut parser = Parser { tokens: Tokens::new(text), find, depth: 0 };
    let elements = parser.elements()?;
    match parser.tokens.rest() {
        "" => Ok(elements.into_iter().map(|element| element.0).collect()),
        rest => Err(format!("unexpected '{rest}' in the format")),
    }
}

#[derive(Logos, Clone, Copy, PartialEq, Debug)]
#[logos(skip r"\s+")]
enum Token<'a> {
    #[regex("`[^`]*`", |token| inside(token.slice()))]
    Literal(&'a str),
    #[regex("\"[^\"]*\"", |token| inside(token.slice()))]
    Text(&'a str),
    #[regex(r"\$[A-Za-z0-9_$-]*", |token| &token.slice()[1..])]
    Name(&'a str),
    #[regex("[A-Za-z0-9_-]+")]
    Word(&'a str),
    #[token("(", |_| "(")]
    #[token(")", |_| ")")]
    #[token("<", |_| "<")]
    #[token(">", |_| ">")]
    #[token(",", |_| ",")]
    #[token("|", |_| "|")]
    #[token(":", |_| ":")]
    #[token("?", |_| "?")]
    #[token("^", |_| "^")]
    Mark(&'a str),
}

fn inside(quoted: &str) -> &str {
    &quoted[1..quoted.len() - 1]
}

struct Parser<'a> {
    tokens: Tokens<'a, Token<'a>>,
    find: &'a dyn Fn(&str) -> Option<Element>,
    depth: usize,
}

/// An element, and whether `^` follows it.
type Marked = (Element, bool);

impl<'a> Parser<'a> {
    fn accept(&mut self, mark: &'static str) -> bool {
        self.tokens.accept(Token::Mark(mark))
    }
    fn expect(&mut self, mark: &'static str) -> Result<(), String> {
        if self.accept(mark) {
            return Ok(());
        }
        Err(format!("expected '{mark}' before '{}' in the format", self.tokens.rest()))
    }
    /// The next word, or nothing if something else comes next.
    fn word(&mut self) -> &'a str {
        let Some(Ok(Token::Word(word))) = self.tokens.peek() else { return "" };
        self.tokens.skip();
        word
    }
    fn elements(&mut self) -> Result<Vec<Marked>, String> {
        let mut elements = Vec::new();
        while !matches!(self.tokens.peek(), None | Some(Ok(Token::Mark(")" | "|" | "," | ">")))) {
            let element = self.element()?;
            elements.push((element, self.accept("^")));
        }
        Ok(elements)
    }
    fn element(&mut self) -> Result<Element, String> {
        let element = match self.tokens.peek() {
            Some(Ok(Token::Mark("("))) => return self.group(),
            Some(Ok(Token::Literal(literal))) => match literal {
                "" => Element::Space(false),
                " " => Element::Space(true),
                "\\n" => Element::NewLine,
                _ => Element::Literal(literal.to_owned()),
            },
            Some(Ok(Token::Text(text))) => Element::Text(text.to_owned()),
            Some(Ok(Token::Name(name))) => (self.find)(name)
                .ok_or_else(|| format!("the format names '{name}', which isn't declared"))?,
            Some(Err(())) => {
                let rest = self.tokens.rest();
                return Err(match rest.chars().next() {
                    Some('`') => "unexpected end of literal".to_owned(),
                    Some('"') => "unexpected end of string".to_owned(),
                    _ => format!("unexpected '{rest}' in the format"),
                });
            }
            _ => return self.directive(),
        };
        self.tokens.skip();
        Ok(element)
    }
    fn arguments(&mut self) -> Result<Vec<Element>, String> {
        self.expect("(")?;
        let elements = self.separated()?;
        self.expect(")")?;
        Ok(elements)
    }
    fn separated(&mut self) -> Result<Vec<Element>, String> {
        let mut elements = vec![self.element()?];
        while self.accept(",") {
            elements.push(self.element()?);
        }
        Ok(elements)
    }
    fn one_argument(&mut self) -> Result<Box<Element>, String> {
        let mut arguments = self.arguments()?;
        let one = arguments.pop().filter(|_| arguments.is_empty());
        one.map(Box::new).ok_or_else(|| "expected one argument to a directive".to_owned())
    }
    fn directive(&mut self) -> Result<Element, String> {
        if self.depth == 20 {
            return Err("the format is nested too deep".to_owned());
        }
        self.depth += 1;
        let word = self.word();
        let element = match word {
            "attr-dict" => Element::AttrDict { keyword: false },
            "attr-dict-with-keyword" => Element::AttrDict { keyword: true },
            "prop-dict" => Element::PropDict,
            "operands" => Element::Operands,
            "results" => Element::Results,
            "regions" => Element::Regions,
            "successors" => Element::Successors,
            "params" => Element::Params,
            "type" => Element::Type(self.one_argument()?),
            "qualified" => Element::Qualified(self.one_argument()?),
            "ref" => Element::Ref(self.one_argument()?),
            "struct" => Element::Struct(self.arguments()?),
            "functional-type" => self.function_type()?,
            "custom" => self.custom()?,
            "oilist" => self.clauses()?,
            _ => {
                let rest = self.tokens.rest();
                return Err(format!("unknown directive '{word}' before '{rest}'"));
            }
        };
        self.depth -= 1;
        Ok(element)
    }
    fn function_type(&mut self) -> Result<Element, String> {
        let arguments = self.arguments()?;
        let [inputs, results] = <[Element; 2]>::try_from(arguments)
            .map_err(|_| "functional-type takes two arguments".to_owned())?;
        Ok(Element::FunctionType(Box::new(inputs), Box::new(results)))
    }
    fn custom(&mut self) -> Result<Element, String> {
        self.expect("<")?;
        let name = self.word().to_owned();
        self.expect(">")?;
        Ok(Element::Custom(name, self.arguments()?))
    }
    fn clauses(&mut self) -> Result<Element, String> {
        self.expect("(")?;
        let mut clauses = Vec::new();
        loop {
            let Element::Literal(word) = self.element()? else {
                return Err("expected a literal at the start of a clause".to_owned());
            };
            let elements = self.elements()?.into_iter().map(|element| element.0).collect();
            clauses.push((word, elements));
            if !self.accept("|") {
                break;
            }
        }
        self.expect(")")?;
        Ok(Element::Clauses(clauses))
    }
    fn group(&mut self) -> Result<Element, String> {
        self.expect("(")?;
        self.depth += 1;
        if self.depth >= 20 {
            return Err("the format is nested too deep".to_owned());
        }
        let then = self.elements()?;
        self.expect(")")?;
        let mut otherwise = Vec::new();
        if self.accept(":") {
            self.expect("(")?;
            otherwise = self.elements()?;
            self.expect(")")?;
        }
        self.expect("?")?;
        self.depth -= 1;
        let marked = |parts: &[Marked]| parts.iter().find(|part| part.1).map(|part| part.0.clone());
        let inverted = marked(&then).is_none();
        let anchor = marked(&then).or_else(|| marked(&otherwise));
        let anchor = anchor.ok_or("an optional group has no anchor element")?;
        let plain = |parts: Vec<Marked>| parts.into_iter().map(|part| part.0).collect::<Vec<_>>();
        let (then, otherwise) = (plain(then), plain(otherwise));
        if Group::to_read(&then).is_empty() {
            return Err("an optional group has nothing to begin with".to_owned());
        }
        Ok(Element::Group(Group { then, otherwise, anchor: Box::new(anchor), inverted }))
    }
}

/// Whether MLIR writes a space before a literal.
pub(crate) fn space_before(literal: &str, after_sign: bool) -> bool {
    if literal.len() != 1 && literal != "->" {
        return true;
    }
    let without = if after_sign { ">)}]," } else { "<>(){}[]," };
    !literal.starts_with(|c| without.contains(c))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn number(name: &str) -> Option<Element> {
        name.parse().ok().map(Element::Attr)
    }

    #[test]
    fn reads_groups_and_clauses() {
        let elements = parse("(`a` $1^ `` $2)? (`x`) : ($3^)? oilist(`p` $4 | `q`)", &number);
        let [Element::Group(first), Element::Group(second), Element::Clauses(clauses)] =
            &elements.expect("a right format")[..]
        else {
            panic!("other elements");
        };
        assert_eq!((&*first.anchor, first.inverted), (&Element::Attr(1), false));
        assert_eq!(first.then[2], Element::Space(false));
        assert_eq!((&*second.anchor, second.inverted), (&Element::Attr(3), true));
        let words: Vec<_> = clauses.iter().map(|clause| (&*clause.0, clause.1.len())).collect();
        assert_eq!(words, [("p", 1), ("q", 0)]);
    }

    #[test]
    fn names_mistakes() {
        for (text, error) in [
            ("$x", "the format names 'x', which isn't declared"),
            ("(`a` $1)?", "an optional group has no anchor element"),
            ("($1^)", "expected '?' before '' in the format"),
            ("shape($1)", "unknown directive 'shape' before '($1)'"),
            ("`a", "unexpected end of literal"),
            ("$1 )", "unexpected ')' in the format"),
        ] {
            assert_eq!(parse(text, &number), Err(error.to_owned()));
        }
        assert!(parse(&"(".repeat(100_000), &number).is_err());
        assert!(parse(&"type(".repeat(100_000), &number).is_err());
    }

    #[test]
    fn spaces_as_mlir_writes_them() {
        for (literal, after_sign, space) in [
            (",", false, false),
            ("(", false, false),
            ("(", true, true),
            (":", false, true),
            ("->", true, true),
        ] {
            assert_eq!(space_before(literal, after_sign), space, "{literal}");
        }
    }
}
