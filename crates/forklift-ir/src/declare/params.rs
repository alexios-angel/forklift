//! Reads and prints the parameters of declared types and attributes, and numbers with names.
//!
//! The syntax follows `mlir/tools/mlir-tblgen/AttrOrTypeFormatGen.cpp` and `EnumsGen.cpp` of LLVM
//! 23.1.4.

use std::ops::RangeInclusive;

use super::format::{Element, Group, space_before};
use super::{Cases, Condition, ParamKind, ParamSlot, Subject};
use crate::context::Context;
use crate::data::{Attr, Params, Type};
use crate::dialect::{Dialect, ParamDef};
use crate::location::Checked;
use crate::text::{Kind, Printer, Reader, is_bare_identifier};

/// The numbers that a type of this width has.
pub(crate) fn range_of(width: u32, signed: bool) -> RangeInclusive<i128> {
    let width = width.clamp(1, 64);
    if signed { -(1 << (width - 1))..=(1 << (width - 1)) - 1 } else { 0..=(1 << width) - 1 }
}

impl Cases {
    /// The number of a case, or of several cases with the separator between them.
    #[must_use]
    pub fn number(&self, text: &str) -> Option<i64> {
        let one = |name: &str| self.cases.iter().find(|case| case.0 == name).map(|case| case.1);
        match self.separator.as_deref().map(str::trim) {
            Some(separator) if !separator.is_empty() => {
                text.split(separator).try_fold(0, |all, name| Some(all | one(name.trim())?))
            }
            _ => one(text),
        }
    }
    /// The bits of a number that the enum's type has. A case of 255 in 8 bits is kept as -1.
    pub(crate) fn low(&self, number: i64) -> i64 {
        if self.width >= 64 { number } else { number & ((1 << self.width) - 1) }
    }
    /// The name of a number, or the names of the bits in it.
    #[must_use]
    pub fn text(&self, number: i64) -> String {
        let number = self.low(number);
        let exact = self.cases.iter().find(|case| self.low(case.1) == number);
        let Some(separator) = &self.separator else {
            return exact.map(|case| case.0.clone()).unwrap_or_default();
        };
        if number == 0 {
            return exact.map(|case| case.0.clone()).unwrap_or_default();
        }
        let is_group = |case: &&(String, i64)| self.groups_first && case.1.count_ones() > 1;
        let (mut rest, mut names) = (number, Vec::new());
        for (name, value) in self.cases.iter().rev().filter(is_group) {
            if rest & value == *value {
                names.push(name.as_str());
                rest &= !value;
            }
        }
        let is_shown = |case: &&(String, i64)| case.1 != 0 && !is_group(case);
        let left = self.cases.iter().filter(is_shown).filter(|case| rest & case.1 == case.1);
        names.extend(left.map(|case| case.0.as_str()));
        names.join(separator)
    }
    /// The same, in quotes if it isn't a word. Names of bits never are in quotes.
    pub(crate) fn quoted(&self, number: i64) -> String {
        let text = self.text(number);
        let is_word = is_bare_identifier(&text) && !text.contains(['.', '$']);
        if is_word || self.separator.is_some() { text } else { format!("\"{text}\"") }
    }
    pub(crate) fn list(&self) -> String {
        self.cases.iter().map(|case| case.0.as_str()).collect::<Vec<_>>().join(", ")
    }
}

impl Dialect {
    /// The set of named numbers with this name.
    #[must_use]
    pub fn cases(&self, name: &str) -> Option<&Cases> {
        self.enums.iter().find(|cases| cases.name == name)
    }
}

/// A type or an attribute that is being read.
struct Reading<'d> {
    dialect: &'d Dialect,
    record: Option<&'d str>,
    slots: &'d [ParamSlot],
    values: Vec<Option<Attr>>,
}

impl<'d> Reading<'d> {
    fn new(dialect: &'d Dialect, def: &'d ParamDef) -> Self {
        let values = vec![None; def.params.len()];
        Self { dialect, record: def.record.as_deref(), slots: &def.params, values }
    }
    fn is_optional(&self, element: &Element) -> bool {
        match element {
            Element::Attr(at) => self.slots[*at].optional || self.slots[*at].default.is_some(),
            Element::Ref(inner) | Element::Qualified(inner) => self.is_optional(inner),
            Element::Custom(_, parts) => parts.first().is_some_and(|part| self.is_optional(part)),
            _ => false,
        }
    }
    /// The parameters that a struct lists.
    fn members(&self, parts: &[Element]) -> Vec<Element> {
        members(parts, self.slots.len())
    }
}

fn members(parts: &[Element], count: usize) -> Vec<Element> {
    match parts {
        [Element::Params] => (0..count).map(Element::Attr).collect(),
        _ => parts.to_vec(),
    }
}

/// The parameter that a member of a struct is about.
fn subject(element: &Element) -> Option<usize> {
    match element {
        Element::Attr(at) => Some(*at),
        Element::Ref(inner) | Element::Qualified(inner) => subject(inner),
        Element::Custom(_, parts) => parts.first().and_then(subject),
        _ => None,
    }
}

impl Reader<'_> {
    /// Reads what comes after the name of a declared type or attribute. The type is that of an
    /// attribute's value, if something else gives it.
    ///
    /// # Errors
    /// What is wrong with the text.
    pub fn declared_params(
        &mut self,
        dialect: &Dialect,
        def: &ParamDef,
        ty: Option<Type>,
    ) -> Checked<Params> {
        let at = self.place();
        let typed = def.typed_by.map(|typed| &def.params[typed]);
        if ty.is_none() && typed.is_some_and(|slot| !slot.optional && slot.default.is_none()) {
            return self.refuse_at(at, "expected a trailing type");
        }
        let params = match &def.parse {
            Some(parse) => parse(self, ty)?,
            None => self.formatted_params(dialect, def, ty)?,
        };
        match def.verify.as_ref().map(|verify| verify(self.context(), &params)) {
            Some(Err(message)) => self.refuse_at(at, message),
            _ => Ok(params),
        }
    }
    fn formatted_params(
        &mut self,
        dialect: &Dialect,
        def: &ParamDef,
        ty: Option<Type>,
    ) -> Checked<Params> {
        let mut reading = Reading::new(dialect, def);
        if let Some(typed) = def.typed_by {
            reading.values[typed] = ty.map(|ty| self.context().type_attr(ty));
        }
        self.param_elements(def.format.as_deref().unwrap_or(&[]), &mut reading)?;
        for (slot, value) in def.params.iter().zip(&mut reading.values) {
            if value.is_none()
                && let Some(default) = &slot.default
            {
                *value = Some(self.default_param(dialect, slot, default)?);
            }
        }
        Ok(reading.values.into())
    }
    fn default_param(&self, dialect: &Dialect, slot: &ParamSlot, text: &str) -> Checked<Attr> {
        let cx = self.context();
        if let ParamKind::Case(name) = &slot.kind
            && let Some(number) = dialect.cases(name).and_then(|cases| cases.number(text))
        {
            return Ok(cx.int(Type::I64, number));
        }
        crate::text::parse_attr(cx, text)
    }
    fn param_elements(&mut self, elements: &[Element], reading: &mut Reading<'_>) -> Checked {
        elements.iter().try_for_each(|element| self.param_element(element, reading))
    }
    fn param_element(&mut self, element: &Element, reading: &mut Reading<'_>) -> Checked {
        match element {
            Element::Literal(text) => self.literal(text),
            Element::Attr(at) => self.param(*at, reading),
            Element::Qualified(inner) => self.param_element(inner, reading),
            Element::Params => self.all_params(reading),
            Element::Struct(parts) => {
                let parts = reading.members(parts);
                self.struct_params(&parts, reading)
            }
            Element::Group(group) => self.param_group(group, reading),
            Element::Custom(name, parts) => {
                let directive = reading.dialect.directive(name);
                let Some(directive) = directive.and_then(|directive| directive.read_params) else {
                    return self.refuse(format!("custom<{name}> isn't supported yet"));
                };
                directive(self, parts, &mut reading.values)
            }
            _ => Ok(()),
        }
    }
    fn all_params(&mut self, reading: &mut Reading<'_>) -> Checked {
        let count = reading.slots.len();
        for at in 0..count {
            if at > 0 && !self.accept(",") {
                let can_end = (at..count).all(|at| reading.is_optional(&Element::Attr(at)));
                return if can_end { Ok(()) } else { self.wrong_token("expected ','") };
            }
            self.param(at, reading)?;
        }
        Ok(())
    }
    fn param_group(&mut self, group: &Group, reading: &mut Reading<'_>) -> Checked {
        let then = Group::to_read(&group.then);
        let is_there = match &then[0] {
            Element::Literal(text) => self.accept(text),
            Element::Struct(_) => self.sees_word(),
            Element::Custom(..) | Element::Params | Element::Attr(_) => self.sees_param(),
            _ => false,
        };
        if !is_there {
            return self.param_elements(Group::to_read(&group.otherwise), reading);
        }
        let rest = if matches!(then[0], Element::Literal(_)) { &then[1..] } else { then };
        self.param_elements(rest, reading)
    }
    /// Whether what is next could be a parameter.
    fn sees_param(&self) -> bool {
        self.sees_attr() || self.sees_word() || matches!(self.token.kind, Kind::Integer)
    }
    fn struct_params(&mut self, parts: &[Element], reading: &mut Reading<'_>) -> Checked {
        let optional = parts.iter().filter(|part| reading.is_optional(part)).count();
        if optional == parts.len() && !self.sees_word() {
            return Ok(());
        }
        let mut seen = vec![false; parts.len()];
        loop {
            let part = self.struct_part(parts, &seen, reading)?;
            seen[part] = true;
            // If none can be left out, a comma after the last one belongs to what follows.
            let is_done = if optional == 0 { !seen.contains(&false) } else { !self.accept(",") };
            if is_done {
                break;
            }
            if optional == 0 {
                self.literal(",")?;
            }
        }
        let missing =
            parts.iter().zip(seen).find(|(part, seen)| !seen && !reading.is_optional(part));
        match missing.and_then(|(part, _)| subject(part)) {
            None => Ok(()),
            Some(param) => {
                let name = &reading.slots[param].name;
                self.refuse(format!("struct is missing required parameter: {name}"))
            }
        }
    }
    /// Reads `name = value`, and tells which part it was.
    fn struct_part(
        &mut self,
        parts: &[Element],
        seen: &[bool],
        reading: &mut Reading<'_>,
    ) -> Checked<usize> {
        let at = self.place();
        let Some(name) = self.accept_word() else {
            let no_name = "expected a parameter name in struct".to_owned();
            let no_word = self.refuse("expected valid keyword");
            return no_word.map_err(|error| self.also_refuse(error, at, no_name));
        };
        self.literal("=")?;
        let is_named =
            |part: &Element| subject(part).is_some_and(|param| reading.slots[param].name == name);
        let Some(part) = parts.iter().position(is_named).filter(|&part| !seen[part]) else {
            return self.refuse(format!("duplicate or unknown struct parameter name: {name}"));
        };
        let bracketed = part + 1 != parts.len() && is_open_list(&parts[part], reading.slots);
        if bracketed {
            self.literal("[")?;
        }
        self.param_element(&parts[part], reading)?;
        if bracketed {
            self.literal("]")?;
        }
        Ok(part)
    }
    fn param(&mut self, at: usize, reading: &mut Reading<'_>) -> Checked {
        let slot = &reading.slots[at];
        let value = self.param_value(reading.dialect, &slot.kind).map_err(|error| {
            let Some((record, cpp)) = reading.record.zip(slot.cpp.as_ref()) else { return error };
            let name = &slot.name;
            let message = format!("failed to parse {record} parameter '{name}' which is to be a");
            self.also_refuse(error, self.place(), format!("{message} `{cpp}`"))
        })?;
        reading.values[at] = Some(value);
        Ok(())
    }
    fn param_value(&mut self, dialect: &Dialect, kind: &ParamKind) -> Checked<Attr> {
        let cx = self.context();
        match kind {
            ParamKind::Int { width, signed } => self
                .integer_in(range_of(*width, *signed))
                .map(|number| cx.int(Type::I64, number as i64)),
            ParamKind::Bool => match () {
                () if self.accept("true") => Ok(Attr::TRUE),
                () if self.accept("false") => Ok(Attr::FALSE),
                () => self.refuse("expected 'true' or 'false'"),
            },
            ParamKind::String => match self.accept_string() {
                Some(text) => Ok(cx.string(&text)),
                None => self.refuse("expected string"),
            },
            ParamKind::Float => self.float_param(),
            ParamKind::Type(condition) => self.type_param(condition),
            ParamKind::Attr(condition) => self.attr_param(condition),
            ParamKind::DeclaredType(of, name) => {
                self.short_type(of, name).map(|ty| cx.type_attr(ty))
            }
            ParamKind::DeclaredAttr(of, name) => self.short_attr(of, name, None),
            ParamKind::Case(name) => match dialect.cases(name) {
                Some(cases) => self.case(cases).map(|number| cx.int(Type::I64, number)),
                None => self.refuse(format!("the enum '{name}' isn't declared")),
            },
            ParamKind::List(item) => {
                let mut items = Vec::new();
                self.list(|r| r.param_value(dialect, item).map(|value| items.push(value)))?;
                Ok(cx.array(&items))
            }
        }
    }
    fn float_param(&mut self) -> Checked<Attr> {
        let at = self.place();
        let attr = self.attr()?;
        let cx = self.context();
        if cx.as_float(attr).is_some() {
            return Ok(attr);
        }
        let wanted = "expected attribute of type 'builtin.float'";
        self.refuse_at(at, format!("{wanted}, but found attribute '{}'", cx.show_attr(attr)))
    }
    fn type_param(&mut self, condition: &Condition) -> Checked<Attr> {
        let at = self.place();
        let ty = self.ty()?;
        match condition.holds_in(self.context(), None, Subject::Type(ty)) {
            true => Ok(self.context().type_attr(ty)),
            false => self.wrong_type(at, condition, ty),
        }
    }
    fn attr_param(&mut self, condition: &Condition) -> Checked<Attr> {
        let at = self.place();
        let attr = self.attr()?;
        match condition.holds_in(self.context(), None, Subject::Attr(attr)) {
            true => Ok(attr),
            false => self.refuse_at(at, "invalid kind of attribute specified"),
        }
    }
    /// An error about a type that is not of the kind that has to be here.
    pub(crate) fn wrong_type<T>(&self, at: usize, wanted: &Condition, got: Type) -> Checked<T> {
        let names = wanted
            .type_name()
            .map(|wanted| format!(": expected {wanted}, but found {}", self.context().quoted(got)));
        let names = names.unwrap_or_default();
        self.refuse_at(at, format!("invalid kind of type specified{names}"))
    }
    /// Whether a whole number is next.
    #[must_use]
    pub fn sees_integer(&self) -> bool {
        matches!(self.token.kind, Kind::Integer)
            || ["-", "true", "false"].iter().any(|t| self.sees(t))
    }
    /// Reads a whole number of up to 64 bits.
    ///
    /// # Errors
    /// If there is none, or it needs more bits.
    pub fn integer(&mut self) -> Checked<i64> {
        // A number of 64 bits without a sign wraps around.
        self.integer_in(i64::MIN.into()..=u64::MAX.into()).map(|value| value as i64)
    }
    /// Reads a number, which has to be in a range.
    ///
    /// # Errors
    /// What is wrong with the text.
    pub fn integer_in(&mut self, range: RangeInclusive<i128>) -> Checked<i128> {
        let at = self.place();
        // MLIR reads `true` as a number of one bit, which is -1 where numbers have a sign.
        let one = if range.contains(&-1) { -1 } else { 1 };
        for (word, value) in [("false", 0), ("true", one)] {
            if self.accept(word) {
                return Ok(value);
            }
        }
        if !self.sees_integer() {
            return self.refuse("expected integer value");
        }
        let negative = self.accept("-");
        let digits = self.expect_kind(Kind::Integer, "expected integer value")?;
        let value = crate::int::Int::parse(digits).and_then(|value| {
            let value = num_bigint::BigInt::from(value);
            i128::try_from(if negative { -value } else { value }).ok()
        });
        match value.filter(|value| range.contains(value)) {
            Some(value) => Ok(value),
            None => self.refuse_at(at, "integer value too large"),
        }
    }
    /// Reads the name of a case. Cases that can be given together have their separator between
    /// them.
    ///
    /// # Errors
    /// What is wrong with the text.
    pub fn case(&mut self, cases: &Cases) -> Checked<i64> {
        if !cases.is_attribute {
            return self.case_number(cases);
        }
        let at = self.place();
        let mut number = 0;
        loop {
            let text = self.accept_string();
            let word = match text {
                Some(text) => text,
                None => match self.accept_word() {
                    Some(word) => word.to_owned(),
                    None => return self.refuse("expected valid keyword or string"),
                },
            };
            let Some(one) = cases.number(&word) else {
                let (cpp, list) = (&cases.cpp, cases.list());
                return self.refuse_at(at, format!("expected {cpp} to be one of: {list}"));
            };
            number |= one;
            let separator = cases.separator.as_deref().map(str::trim);
            if !separator.is_some_and(|separator| self.accept(separator)) {
                return Ok(number);
            }
        }
    }
    /// Reads the name of a case, or those of several bits, as properties are read.
    pub(crate) fn case_number(&mut self, cases: &Cases) -> Checked<i64> {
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
    /// Reads an attribute of a declared kind, which can leave out its dialect and name.
    ///
    /// # Errors
    /// What is wrong with the text.
    pub fn short_attr(&mut self, dialect: &str, name: &str, ty: Option<Type>) -> Checked<Attr> {
        let cx = self.context();
        let at = self.place();
        let number = cx.attr_number(dialect, name);
        let short = number.map(|number| (number, cx.attr_def(number)));
        let attr = match short {
            Some((definition, (dialect, def)))
                if self.token.kind != Kind::Hash && def.has_syntax() =>
            {
                let params = self.declared_params(dialect, def, ty)?;
                return Ok(cx.attr(crate::data::AttrData::Dialect { definition, params }));
            }
            _ => self.attr_of(ty)?,
        };
        match cx.attr_data(attr) {
            crate::data::AttrData::Dialect { definition, .. } if Some(*definition) == number => {
                Ok(attr)
            }
            _ => self.refuse_at(at, "invalid kind of attribute specified"),
        }
    }
    /// Reads a type of a declared kind, which can leave out its dialect and name.
    ///
    /// # Errors
    /// What is wrong with the text.
    pub fn short_type(&mut self, dialect: &str, name: &str) -> Checked<Type> {
        let cx = self.context();
        let short = cx.type_number(dialect, name).map(|number| (number, cx.type_def(number)));
        match short {
            Some((definition, (dialect, def)))
                if self.token.kind != Kind::Exclamation && def.has_syntax() =>
            {
                let params = self.declared_params(dialect, def, None)?;
                Ok(cx.ty(crate::data::TypeData::Dialect { definition, params }))
            }
            _ => self.ty(),
        }
    }
}

/// Whether a parameter is a list that needs brackets when something comes after it.
fn is_open_list(part: &Element, slots: &[ParamSlot]) -> bool {
    matches!(part, Element::Attr(at) if matches!(slots[*at].kind, ParamKind::List(_)))
}

/// How the text before a part ends, which decides on a space.
#[derive(Clone, Copy)]
pub(crate) struct Spacing {
    pub(crate) wants_space: bool,
    pub(crate) after_sign: bool,
}

impl Spacing {
    /// Writes a literal.
    pub(crate) fn literal(&mut self, p: &mut Printer<'_>, text: &str) {
        if self.wants_space && space_before(text, self.after_sign) {
            p.text(" ");
        }
        p.text(text);
        self.pass_literal(text);
    }
    pub(crate) fn pass_literal(&mut self, text: &str) {
        self.wants_space = text.len() != 1 || !"<({[".contains(text);
        self.after_sign = !text.starts_with(|c: char| c == '_' || c.is_ascii_alphabetic());
    }
    /// Goes past parts that aren't written. MLIR decides on spaces when it generates the code, so
    /// they count too.
    pub(crate) fn pass<'e>(&mut self, elements: impl IntoIterator<Item = &'e Element>) {
        elements.into_iter().for_each(|element| self.pass_one(element));
    }
    fn pass_one(&mut self, element: &Element) {
        match element {
            Element::Literal(text) => self.pass_literal(text),
            Element::Space(wanted) => *self = Self { wants_space: false, after_sign: !wanted },
            Element::NewLine => {}
            Element::Group(group) => self.pass(group.then.iter().chain(&group.otherwise)),
            Element::Clauses(clauses) => {
                for (word, parts) in clauses {
                    self.pass_literal(word);
                    self.pass(parts);
                }
            }
            Element::AttrDict { .. } | Element::PropDict => self.after_sign = false,
            _ => *self = Self { wants_space: true, after_sign: false },
        }
    }
    /// Writes a space, or takes back the one that would come.
    pub(crate) fn space(&mut self, p: &mut Printer<'_>, wanted: bool) {
        if wanted {
            p.text(" ");
        }
        self.after_sign = !wanted;
        self.wants_space = false;
    }
    /// Writes the space before something that isn't a literal.
    pub(crate) fn before(&mut self, p: &mut Printer<'_>) {
        if self.wants_space || !self.after_sign {
            p.text(" ");
        }
        self.after_sign = false;
        self.wants_space = true;
    }
}

/// A type or an attribute to print.
struct Showing<'d> {
    dialect: &'d Dialect,
    slots: &'d [ParamSlot],
    values: &'d Params,
    spacing: Spacing,
}

impl Showing<'_> {
    /// Whether a parameter is there and isn't what a missing one stands for.
    fn is_there(&self, cx: &Context, element: &Element) -> bool {
        let all = |parts: &[Element]| parts.iter().any(|part| self.is_there(cx, part));
        match element {
            Element::Attr(at) => {
                let (slot, value) = (&self.slots[*at], self.values[*at]);
                let default = slot.default.as_ref().and_then(|text| match &slot.kind {
                    ParamKind::Case(name) => {
                        Some(cx.int(Type::I64, self.dialect.cases(name)?.number(text)?))
                    }
                    _ => crate::text::parse_attr(cx, text).ok(),
                });
                value.is_some() && value != default
            }
            Element::Struct(parts) => all(&members(parts, self.slots.len())),
            Element::Params => all(&members(&[Element::Params], self.slots.len())),
            Element::Custom(_, parts) => all(parts),
            Element::Qualified(inner) | Element::Ref(inner) => self.is_there(cx, inner),
            _ => true,
        }
    }
}

impl<'a> Printer<'a> {
    /// Writes what comes after the name of a declared type or attribute.
    pub(crate) fn declared_params(&mut self, dialect: &Dialect, def: &ParamDef, values: &Params) {
        if let Some(print) = &def.print {
            return print(self, values);
        }
        let elements = def.format.as_deref().unwrap_or(&[]);
        let spacing = Spacing { wants_space: false, after_sign: true };
        let mut showing = Showing { dialect, slots: &def.params, values, spacing };
        self.show_elements(elements, &mut showing);
    }
    fn show_elements(&mut self, elements: &[Element], showing: &mut Showing<'_>) {
        for element in elements {
            self.show_element(element, showing);
        }
    }
    fn show_element(&mut self, element: &Element, showing: &mut Showing<'_>) {
        let cx = self.context();
        match element {
            Element::Literal(text) => showing.spacing.literal(self, text),
            Element::Space(wanted) => showing.spacing.space(self, *wanted),
            Element::Params => self.show_members(&[Element::Params], showing, false),
            Element::Struct(parts) => self.show_members(parts, showing, true),
            Element::Group(group) => {
                if showing.is_there(cx, &group.anchor) == group.inverted {
                    return self.show_elements(&group.otherwise, showing);
                }
                // What comes after the group follows the other branch, whichever was written.
                let before = showing.spacing;
                self.show_elements(&group.then, showing);
                showing.spacing = before;
                showing.spacing.pass(&group.otherwise);
            }
            Element::Attr(_) | Element::Qualified(_) | Element::Custom(..) => {
                if showing.is_there(cx, element) {
                    showing.spacing.before(self);
                    self.show_value(element, showing);
                } else {
                    showing.spacing.pass([element]);
                }
            }
            _ => {}
        }
    }
    fn show_members(&mut self, parts: &[Element], showing: &mut Showing<'_>, named: bool) {
        let cx = self.context();
        let parts = members(parts, showing.slots.len());
        let shown: Vec<_> = parts.iter().filter(|part| showing.is_there(cx, part)).collect();
        if shown.is_empty() {
            return showing.spacing.pass([&Element::Params]);
        }
        showing.spacing.before(self);
        for (number, part) in shown.into_iter().enumerate() {
            if number > 0 {
                self.text(", ");
            }
            let bracketed =
                named && parts.last() != Some(part) && is_open_list(part, showing.slots);
            if named && let Some(param) = subject(part) {
                self.text(&showing.slots[param].name);
                self.text(if bracketed { " = [" } else { " = " });
            }
            self.show_value(part, showing);
            if bracketed {
                self.text("]");
            }
        }
    }
    fn show_value(&mut self, element: &Element, showing: &Showing<'_>) {
        match element {
            Element::Attr(at) => {
                if let Some(value) = showing.values[*at] {
                    self.param_value(showing.dialect, &showing.slots[*at].kind, value);
                }
            }
            Element::Qualified(inner) => {
                if let Some(value) = subject(inner).and_then(|at| showing.values[at]) {
                    self.attr(value);
                }
            }
            Element::Custom(name, parts) => {
                let directive = showing.dialect.directive(name);
                if let Some(print) = directive.and_then(|directive| directive.print_params) {
                    print(self, parts, showing.values);
                }
            }
            _ => {}
        }
    }
    fn param_value(&mut self, dialect: &Dialect, kind: &ParamKind, value: Attr) {
        let cx = self.context();
        match kind {
            ParamKind::Int { signed: false, .. } => {
                let number = cx.as_i64(value).unwrap_or(0).cast_unsigned();
                self.text(&number.to_string());
            }
            ParamKind::Int { .. } | ParamKind::Bool | ParamKind::Float => {
                self.attr_with(value, crate::text::TypeSuffix::Omit);
            }
            ParamKind::String => self.quoted(cx.as_str(value).unwrap_or_default()),
            ParamKind::Attr(_) | ParamKind::Type(_) => self.attr(value),
            ParamKind::DeclaredType(..) => {
                if let Some(ty) = cx.as_type(value) {
                    self.short_type(ty);
                }
            }
            ParamKind::DeclaredAttr(..) => self.short_attr(value),
            ParamKind::Case(name) => {
                let number = cx.as_i64(value).unwrap_or(0);
                let Some(cases) = dialect.cases(name) else { return };
                let is_bare = cases.is_attribute;
                self.text(&if is_bare { cases.text(number) } else { cases.quoted(number) });
            }
            ParamKind::List(item) => {
                self.list(cx.as_array(value).unwrap_or(&[]), |p, &value| {
                    p.param_value(dialect, item, value);
                });
            }
        }
    }
    /// Writes an attribute without its dialect and name, if it is a declared one with a syntax that
    /// writes something.
    pub fn short_attr(&mut self, attr: Attr) {
        let cx = self.context();
        if let crate::data::AttrData::Dialect { definition, params } = cx.attr_data(attr)
            && let (dialect, def) = cx.attr_def(*definition)
            && def.has_syntax()
            && !self.is_collecting()
            && (self.alias_of(attr) || self.writes(|p| p.declared_params(dialect, def, params)))
        {
            return;
        }
        self.attr(attr);
    }
    /// Writes a type without its dialect and name, if it is a declared one with a syntax that
    /// writes something.
    pub fn short_type(&mut self, ty: Type) {
        let cx = self.context();
        if let crate::data::TypeData::Dialect { definition, params } = cx.type_data(ty)
            && let (dialect, def) = cx.type_def(*definition)
            && def.has_syntax()
            && !self.is_collecting()
            && (self.alias_of_type(ty) || self.writes(|p| p.declared_params(dialect, def, params)))
        {
            return;
        }
        self.ty(ty);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn flags(groups_first: bool) -> Cases {
        let cases = [("none", 0), ("a", 1), ("b", 2), ("c", 4), ("ab", 3), ("all", 7)];
        Cases {
            summary: "flags".to_owned(),
            name: "Flags".into(),
            cpp: "Flags".into(),
            width: 32,
            cases: cases.map(|(name, value)| (name.to_owned(), value)).to_vec(),
            separator: Some(",".into()),
            groups_first,
            is_attribute: false,
        }
    }

    #[test]
    fn names_of_bits() {
        for (number, text) in [(0, "none"), (3, "ab"), (5, "a,c"), (7, "all")] {
            assert_eq!(flags(true).text(number), text);
            assert_eq!(flags(true).number(text), Some(number));
        }
        assert_eq!(flags(false).text(3), "a,b,ab");
        assert_eq!(flags(true).number("a,x"), None);
    }
}
