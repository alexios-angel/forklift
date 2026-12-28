//! Reads and prints properties where a format names them.
//!
//! The syntax and the messages follow `mlir/include/mlir/IR/Properties.td` and `EnumAttr.td`, and
//! what `mlir/tools/mlir-tblgen/EnumsGen.cpp` generates, of LLVM 23.1.4.

use super::super::{Kind, Printer, Reader, is_bare_identifier};
use crate::context::Context;
use crate::data::{Attr, AttrData};
use crate::declare::params::range_of;
use crate::declare::property::{Case, Property};
use crate::declare::{AttrSlot, Cases};
use crate::dialect::Dialect;
use crate::location::{Checked, Diagnostic};

/// Why a property can't be read: an error, or nothing if only the property as a whole is wrong.
type Unread = Option<Box<Diagnostic>>;

impl Reader<'_> {
    /// Whether the value of a property begins here.
    pub(super) fn sees_property(&self, property: &Property, dialect: &Dialect) -> bool {
        match property {
            Property::Int { .. } | Property::Bool => self.sees_integer(),
            Property::String => self.token.kind == Kind::String,
            Property::Unit => self.sees("unit") || self.sees("unit_absent"),
            Property::Case(Case { named: Some(word), .. }) => self.sees(word),
            Property::Case(case) => {
                let is_case = |cases: &Cases| cases.number(self.spelling()).is_some();
                self.sees_word() && dialect.cases(&case.of).is_some_and(is_case)
            }
            Property::Option { of, bare } => {
                let has_value =
                    if *bare { self.sees_property(of, dialect) } else { self.sees("some") };
                self.sees("none") || has_value
            }
            Property::List(_) | Property::Numbers(_) => self.sees("["),
            Property::ByHand(_) => false,
        }
    }
    /// Reads the property of a slot. One that was looked for is there, so that a mistake in it needs
    /// no more words.
    pub(super) fn property_slot(
        &mut self,
        slot: &AttrSlot,
        property: &Property,
        dialect: &Dialect,
        was_looked_for: bool,
    ) -> Checked<Attr> {
        let at = self.place();
        let (name, summary) = (&slot.name, &slot.constraint.summary);
        let expected = format!("invalid value for property {name}, expected {summary}");
        self.property(property, dialect).map_err(|error| match error {
            Some(error) if was_looked_for => error,
            Some(error) => self.also_refuse(error, at, expected),
            None => self.error_at(at, self.with_op(expected)),
        })
    }
    fn property(&mut self, property: &Property, dialect: &Dialect) -> Result<Attr, Unread> {
        let cx = self.context();
        Ok(match property {
            Property::Int { width, signed } => {
                let number = self.integer_in(range_of(*width, *signed))?;
                cx.int(cx.int_type(*width), number as i64)
            }
            Property::Bool => match self.integer_in(0..=1)? {
                0 => Attr::FALSE,
                _ => Attr::TRUE,
            },
            Property::String => match self.accept_string() {
                Some(text) => cx.string(&text),
                None => return Ok(self.refuse("expected string")?),
            },
            Property::Unit if self.accept("unit") => Attr::UNIT,
            Property::Unit if self.accept("unit_absent") => Attr::FALSE,
            Property::Unit => return Ok(self.refuse("expected 'unit' or 'unit_absent'")?),
            Property::Case(case) => self.case_property(case, dialect)?,
            Property::Option { .. } if self.accept("none") => cx.array(&[]),
            Property::Option { of, bare: true } if self.sees_property(of, dialect) => {
                cx.array(&[self.property(of, dialect)?])
            }
            Property::Option { bare: true, .. } => return Err(None),
            Property::Option { of, .. } => {
                if !self.accept("some") {
                    return Ok(self.refuse("expected 'none' or 'some<prop>'")?);
                }
                self.literal("<")?;
                let value = self.property(of, dialect)?;
                self.literal(">")?;
                cx.array(&[value])
            }
            Property::List(of) => cx.array(&self.property_list(of, dialect)?),
            Property::Numbers(width) => {
                let number = Property::Int { width: *width, signed: true };
                let items = self.property_list(&number, dialect)?;
                numbers(cx, *width, items.iter().filter_map(|&item| cx.as_i64(item)))
            }
            Property::ByHand(name) => {
                return Ok(self.refuse(format!("the property '{name}' has no syntax"))?);
            }
        })
    }
    fn property_list(&mut self, of: &Property, dialect: &Dialect) -> Result<Vec<Attr>, Unread> {
        self.literal("[")?;
        let mut items = Vec::new();
        while !self.accept("]") {
            if !items.is_empty() {
                self.expect(",", "expected ']'")?;
            }
            items.push(self.property(of, dialect)?);
        }
        Ok(items)
    }
    fn case_property(&mut self, case: &Case, dialect: &Dialect) -> Checked<Attr> {
        let Some(cases) = dialect.cases(&case.of) else {
            return self.refuse(format!("the enum '{}' isn't declared", case.of));
        };
        if let Some(word) = &case.named {
            self.literal(word)?;
            self.literal("<")?;
        }
        let number = self.case_number(cases)?;
        if case.named.is_some() {
            self.literal(">")?;
        }
        Ok(case.keep(self.context(), cases, number))
    }
    /// Reads the name of a case, or those of several bits.
    fn case_number(&mut self, cases: &Cases) -> Checked<i64> {
        let (mut number, mut after) = (0, String::new());
        let (summary, separator) = (&cases.summary, cases.separator.as_deref().map(str::trim));
        loop {
            let at = self.place();
            let word = self.accept_word().map(str::to_owned);
            let word = word.or_else(|| separator.is_none().then(|| self.accept_string())?);
            let Some(word) = word else {
                return self.refuse_at(at, format!("expected keyword for {summary}{after}"));
            };
            let Some(one) = cases.number(&word) else {
                let list = cases.list();
                let message = format!("expected one of [{list}] for {summary}, got: {word}");
                return self.refuse_at(at, message);
            };
            number |= one;
            match separator {
                Some(separator) if self.accept(separator) => {
                    after = format!(" after '{separator}'");
                }
                _ => return Ok(number),
            }
        }
    }
}

fn numbers(cx: &Context, width: u32, items: impl Iterator<Item = i64>) -> Attr {
    if width == 32 {
        let items: Vec<_> = items.filter_map(|item| i32::try_from(item).ok()).collect();
        return cx.i32_array(&items);
    }
    cx.i64_array(&items.collect::<Vec<_>>())
}

impl Printer<'_> {
    /// Writes the value of a property.
    pub(super) fn property(&mut self, property: &Property, dialect: &Dialect, value: Attr) {
        let cx = self.context();
        match property {
            Property::Int { signed, .. } => match cx.attr_data(value) {
                AttrData::Integer { value, .. } if !signed => {
                    self.text(&value.unsigned().to_string());
                }
                _ => self.text(&cx.as_i64(value).unwrap_or(0).to_string()),
            },
            Property::Bool => self.text(if value == Attr::TRUE { "true" } else { "false" }),
            Property::String => self.quoted(cx.as_str(value).unwrap_or("")),
            Property::Unit => self.text(if value == Attr::UNIT { "unit" } else { "unit_absent" }),
            Property::Case(case) => {
                let Some(cases) = dialect.cases(&case.of) else { return };
                let text = case_text(cases, case.number(cx, value).unwrap_or(0));
                match &case.named {
                    Some(word) => self.text(&format!("{word}<{text}>")),
                    None => self.text(&text),
                }
            }
            Property::Option { of, bare } => match cx.as_array(value) {
                Some(&[item]) if *bare => self.property(of, dialect, item),
                Some(&[item]) => {
                    self.text("some<");
                    self.property(of, dialect, item);
                    self.text(">");
                }
                _ => self.text("none"),
            },
            Property::List(of) => {
                self.text("[");
                let items = cx.as_array(value).unwrap_or(&[]);
                self.list(items, |p, &item| p.property(of, dialect, item));
                self.text("]");
            }
            Property::Numbers(_) => self.numbers(value),
            Property::ByHand(_) => self.attr(value),
        }
    }
}

/// The name of a case, in quotes if it isn't a word. Names of bits never are in quotes.
fn case_text(cases: &Cases, number: i64) -> String {
    let text = cases.text(number);
    let is_word = is_bare_identifier(&text) && !text.contains(['.', '$']);
    if is_word || cases.separator.is_some() { text } else { format!("\"{text}\"") }
}
