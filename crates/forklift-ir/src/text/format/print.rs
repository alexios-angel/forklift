//! Prints operations by their format.

use super::super::{Printer, TypeSuffix, is_bare_identifier};
use super::{Declared, unit_anchor, unit_attr};
use crate::body::{BlockId, OpRef, RegionId};
use crate::context::Context;
use crate::data::{Attr, AttrData, Str, Type};
use crate::declare::format::{Element, Group};
use crate::declare::params::Spacing;
use crate::declare::{AttrSlot, Condition, Count};
use crate::dialect::Trait;

/// An operation that is printed by its format.
struct Shown<'a, 'd> {
    op: OpRef<'a>,
    declared: Declared<'d>,
    operands: Vec<std::ops::Range<usize>>,
    results: Vec<std::ops::Range<usize>>,
}

impl Shown<'_, '_> {
    fn regions(&self, slot: usize) -> &[RegionId] {
        let slots = &self.declared.shape.regions;
        let all = self.op.regions();
        let more = (all.len() + 1).saturating_sub(slots.len());
        let size = |many: bool| if many { more } else { 1 };
        let start: usize = slots[..slot].iter().map(|slot| size(slot.many)).sum();
        all.get(start..start + size(slots[slot].many)).unwrap_or(&[])
    }
    fn successors(&self, slot: usize) -> &[BlockId] {
        let slots = &self.declared.shape.successors;
        let all = self.op.successors();
        let more = (all.len() + 1).saturating_sub(slots.len());
        let size = |many: bool| if many { more } else { 1 };
        let start: usize = slots[..slot].iter().map(|slot| size(slot.many)).sum();
        all.get(start..start + size(slots[slot].many)).unwrap_or(&[])
    }
    /// The types that a type directive is about.
    fn types(&self, of: &Element) -> Vec<Type> {
        let op = self.op;
        let part = |range: &std::ops::Range<usize>, types: Vec<Type>| types[range.clone()].to_vec();
        match of {
            Element::Operand(slot) => part(&self.operands[*slot], op.operand_types().collect()),
            Element::Result(slot) => part(&self.results[*slot], op.result_types().collect()),
            Element::Operands => op.operand_types().collect(),
            Element::Results => op.result_types().collect(),
            Element::Qualified(inner) => self.types(inner),
            _ => Vec::new(),
        }
    }
    /// Whether a group with this anchor is there.
    fn is_there(&self, cx: &Context, anchor: &Element) -> bool {
        match anchor {
            Element::Operand(slot) => !self.operands[*slot].is_empty(),
            Element::Result(slot) => !self.results[*slot].is_empty(),
            Element::Region(slot) => {
                let has_blocks = |&region: &RegionId| self.op.body.entry(region).is_some();
                let regions = self.regions(*slot);
                if self.declared.shape.regions[*slot].many {
                    !regions.is_empty()
                } else {
                    regions.first().is_some_and(has_blocks)
                }
            }
            Element::Successor(slot) => !self.successors(*slot).is_empty(),
            Element::Attr(slot) => {
                let slot = &self.declared.shape.attrs[*slot];
                let value = self.op.attr(cx, &slot.name);
                value.is_some() && value != cx.default_attr(self.op.name(), &slot.name)
            }
            Element::Type(inner) | Element::Qualified(inner) | Element::Ref(inner) => {
                self.is_there(cx, inner)
            }
            Element::FunctionType(inputs, _) => self.is_there(cx, inputs),
            Element::Custom(_, parts) => parts.iter().any(|part| self.is_there(cx, part)),
            _ => false,
        }
    }
}

/// All that an element writes, for clauses, which are there if one of them is.
fn leaves<'e>(element: &'e Element, into: &mut Vec<&'e Element>) {
    match element {
        Element::Custom(_, parts) => parts.iter().for_each(|part| leaves(part, into)),
        Element::Group(group) => {
            group.then.iter().chain(&group.otherwise).for_each(|part| leaves(part, into));
        }
        Element::FunctionType(inputs, results) => {
            leaves(inputs, into);
            leaves(results, into);
        }
        Element::Qualified(inner) => leaves(inner, into),
        Element::Attr(_) | Element::Operand(_) | Element::Result(_) | Element::Region(_) => {
            into.push(element);
        }
        _ => {}
    }
}

impl<'a> Printer<'a> {
    /// Writes an operation by its declared format, after its name. Tells whether it can: an
    /// operation that doesn't fit its declaration is written in the generic form.
    pub(in crate::text) fn can_format(&self, op: OpRef<'a>) -> bool {
        let cx = self.context();
        let Some(declared) = Declared::of(cx, op.name()) else { return false };
        let shape = declared.shape;
        let is_missing = |slot: &AttrSlot| slot.is_needed() && op.attr(cx, &slot.name).is_none();
        let enough = |have: usize, many: bool, slots: usize| have == slots || many;
        shape.operand_groups(cx, op).is_some()
            && shape.result_groups(cx, op).is_some()
            && !shape.attrs.iter().any(is_missing)
            && enough(op.regions().len(), shape.regions.iter().any(|r| r.many), shape.regions.len())
            && enough(
                op.successors().len(),
                shape.successors.iter().any(|s| s.many),
                shape.successors.len(),
            )
    }
    pub(in crate::text) fn by_format(&mut self, op: OpRef<'a>) {
        let cx = self.context();
        let Some(declared) = Declared::of(cx, op.name()) else { return };
        let shape = declared.shape;
        let shown = Shown {
            op,
            declared,
            operands: shape.operand_groups(cx, op).unwrap_or_default(),
            results: shape.result_groups(cx, op).unwrap_or_default(),
        };
        let mut spacing = Spacing { wants_space: true, after_sign: false };
        self.format_elements(&declared.format.elements, &shown, &mut spacing);
    }
    fn format_elements(&mut self, elements: &[Element], shown: &Shown<'a, '_>, s: &mut Spacing) {
        for element in elements {
            self.format_element(element, shown, s);
        }
    }
    fn format_element(&mut self, element: &Element, shown: &Shown<'a, '_>, s: &mut Spacing) {
        match element {
            Element::Literal(text) => s.literal(self, text),
            Element::Space(wanted) => s.space(self, *wanted),
            Element::NewLine => self.line_inside(),
            Element::Group(group) => self.format_group(group, shown, s),
            Element::Clauses(clauses) => {
                for (word, parts) in clauses {
                    self.format_clause(word, parts, shown, s);
                }
            }
            Element::AttrDict { keyword } => {
                self.format_attr_dict(*keyword, shown);
                s.after_sign = false;
            }
            Element::PropDict => {
                self.format_prop_dict(shown);
                s.after_sign = false;
            }
            _ => {
                s.before(self);
                self.format_part(element, shown);
            }
        }
    }
    fn format_clause(
        &mut self,
        word: &str,
        parts: &[Element],
        shown: &Shown<'a, '_>,
        s: &mut Spacing,
    ) {
        let mut written = Vec::new();
        parts.iter().for_each(|part| leaves(part, &mut written));
        if !written.into_iter().any(|part| shown.is_there(self.context(), part)) {
            s.pass_literal(word);
            return s.pass(parts);
        }
        s.literal(self, word);
        if unit_attr(parts, shown.declared.shape).is_none() {
            self.format_elements(parts, shown, s);
        }
    }
    fn format_group(&mut self, group: &Group, shown: &Shown<'a, '_>, s: &mut Spacing) {
        let is_there = shown.is_there(self.context(), &group.anchor) != group.inverted;
        let elided = unit_anchor(group, shown.declared.shape).map(|anchor| anchor.1);
        let elided = elided.filter(|&anchor| group.otherwise.first() != Some(anchor));
        let written = |parts: &'_ [Element]| {
            parts.iter().filter(|&part| elided != Some(part)).cloned().collect::<Vec<_>>()
        };
        let (then, otherwise) = (written(&group.then), written(&group.otherwise));
        if is_there {
            self.format_elements(&then, shown, s);
            s.pass(&otherwise);
        } else {
            s.pass(&then);
            self.format_elements(&otherwise, shown, s);
        }
    }
    fn format_part(&mut self, element: &Element, shown: &Shown<'a, '_>) {
        let shape = shown.declared.shape;
        match element {
            Element::Attr(slot) => self.format_attr(&shape.attrs[*slot], false, shown),
            Element::Qualified(inner) => match &**inner {
                Element::Attr(slot) => self.format_attr(&shape.attrs[*slot], true, shown),
                Element::Type(of) => self.types(shown.types(of)),
                inner => self.format_part(inner, shown),
            },
            Element::Operand(slot) => self.format_operands(*slot, shown),
            Element::Operands => self.values(shown.op.operands()),
            Element::Type(of) => self.format_types(of, shown),
            Element::FunctionType(inputs, results) => {
                self.function_type(shown.types(inputs), shown.types(results).into_iter());
            }
            Element::Custom(name, parts) => {
                let directive = shown.declared.dialect.directive(name);
                if let Some(print) = directive.and_then(|directive| directive.print) {
                    print(self, parts, shown.op);
                }
            }
            _ => self.format_body(element, shown),
        }
    }
    /// Writes regions or blocks to jump to.
    fn format_body(&mut self, element: &Element, shown: &Shown<'a, '_>) {
        let op = shown.op;
        match element {
            Element::Region(slot) => {
                let regions = shown.regions(*slot).to_vec();
                self.format_regions(&regions, shown);
            }
            Element::Regions => self.format_regions(op.regions(), shown),
            Element::Successor(slot) => {
                self.list(shown.successors(*slot).to_vec(), Self::block_name);
            }
            Element::Successors => self.list(op.successors().to_vec(), Self::block_name),
            _ => {}
        }
    }
    fn format_operands(&mut self, slot: usize, shown: &Shown<'a, '_>) {
        let range = &shown.operands[slot];
        let values: Vec<_> = shown.op.operands().skip(range.start).take(range.len()).collect();
        let Count::Groups(sizes) = &shown.declared.shape.operands[slot].count else {
            return self.values(values);
        };
        let groups = groups_of(self.context(), shown.op, sizes, &values);
        self.in_groups(groups, |p, group| p.values(group));
    }
    fn format_types(&mut self, of: &Element, shown: &Shown<'a, '_>) {
        let shape = shown.declared.shape;
        let types = shown.types(of);
        let slot = match of {
            Element::Operand(slot) => &shape.operands[*slot],
            Element::Result(slot) => &shape.results[*slot],
            _ => return self.types(types),
        };
        match (&slot.count, types.as_slice()) {
            (Count::One, &[ty]) if slot.constraint.declared().is_some() => self.short_type(ty),
            (Count::Groups(sizes), _) => {
                let groups = groups_of(self.context(), shown.op, sizes, &types);
                self.in_groups(groups, |p, group| p.types(group));
            }
            _ => self.types(types),
        }
    }
    fn in_groups<T>(&mut self, groups: Vec<Vec<T>>, write: impl Fn(&mut Self, Vec<T>)) {
        self.list(groups, |p, group| {
            p.text("(");
            write(p, group);
            p.text(")");
        });
    }
    fn format_regions(&mut self, regions: &[RegionId], shown: &Shown<'a, '_>) {
        let body = shown.op.body;
        let implicit = shown.declared.implicit_end().is_some();
        self.list(regions, |p, &region| {
            // An end without anything of its own is left out.
            let last = body.entry(region).and_then(|block| body.last_op(block));
            let says_more = last.is_none_or(|last| {
                let last = body.op(last);
                !last.all_attrs(p.context()).is_empty()
                    || last.operands().len() != 0
                    || last.results().len() != 0
            });
            p.region(region, true, !implicit || says_more, false);
        });
    }
    fn format_attr(&mut self, slot: &AttrSlot, qualified: bool, shown: &Shown<'a, '_>) {
        let cx = self.context();
        let Some(value) = shown.op.attr(cx, &slot.name) else { return };
        if let Some(property) = &slot.constraint.property {
            return self.property(property, shown.declared.dialect, value);
        }
        if let Condition::Enum(name) = &slot.constraint.condition {
            let cases = shown.declared.dialect.cases(name);
            let text = cases.zip(cx.as_i64(value)).map(|(cases, number)| cases.text(number));
            let text = text.unwrap_or_default();
            let is_word = is_bare_identifier(&text) && !text.contains(['.', '$']);
            return self.text(&if is_word { text } else { format!("\"{text}\"") });
        }
        if slot.constraint.is_symbol_name()
            && let Some(name) = cx.as_str(value)
        {
            return self.symbol(name);
        }
        if slot.constraint.is_numbers() {
            return self.numbers(value);
        }
        if slot.constraint.only_type.is_some() {
            return self.attr_with(value, TypeSuffix::Omit);
        }
        if slot.constraint.declared().is_some() && !qualified {
            return self.short_attr(value);
        }
        self.attr(value);
    }
    fn format_attr_dict(&mut self, keyword: bool, shown: &Shown<'a, '_>) {
        let cx = self.context();
        let hidden = hidden_attrs(cx, shown);
        let hidden: Vec<_> = hidden.iter().map(String::as_str).collect();
        if shown.declared.format.has(&Element::PropDict) {
            let others = cx.entries(shown.op.body.attrs(shown.op.id));
            return self.optional_dict(others, keyword, &hidden);
        }
        self.optional_dict(&shown.op.all_attrs(cx), keyword, &hidden);
    }
    fn format_prop_dict(&mut self, shown: &Shown<'a, '_>) {
        let cx = self.context();
        let hidden = hidden_attrs(cx, shown);
        let all = shown.op.body.properties(shown.op.id).map_or(&[][..], |all| cx.entries(all));
        let is_shown = |entry: &&(Str, Attr)| !hidden.iter().any(|name| name == cx.text(entry.0));
        let left: Vec<_> = all.iter().filter(is_shown).copied().collect();
        self.text(" ");
        if !left.is_empty() {
            self.text("<");
            self.attr(cx.dict(left));
            self.text(">");
        }
    }
}

/// The attributes that the rest of the format writes, or that are what a missing one stands for.
fn hidden_attrs(cx: &Context, shown: &Shown<'_, '_>) -> Vec<String> {
    let Declared { shape, format, .. } = shown.declared;
    let is_hidden = |(at, slot): &(usize, &AttrSlot)| {
        let value = shown.op.attr(cx, &slot.name);
        let default = cx.default_attr(shown.op.name(), &slot.name);
        format.has(&Element::Attr(*at)) || value.is_some() && value == default
    };
    let mut hidden: Vec<_> = shape
        .attrs
        .iter()
        .enumerate()
        .filter(is_hidden)
        .map(|(_, slot)| slot.name.clone())
        .collect();
    for slot in &shape.operands {
        if let Count::Groups(sizes) = &slot.count {
            hidden.push(sizes.clone());
        }
    }
    if shape.has(Trait::OperandSegments) && !format.has(&Element::Operands) {
        hidden.push("operandSegmentSizes".to_owned());
    }
    if shape.has(Trait::ResultSegments) && !format.has_all_result_types() {
        hidden.push("resultSegmentSizes".to_owned());
    }
    hidden
}

/// Splits values into the groups whose sizes an attribute has.
fn groups_of<T: Copy>(cx: &Context, op: OpRef<'_>, sizes: &str, all: &[T]) -> Vec<Vec<T>> {
    let sizes = op
        .attr(cx, sizes)
        .filter(|&sizes| matches!(cx.attr_data(sizes), AttrData::DenseArray { .. }));
    let sizes = sizes.and_then(|sizes| cx.as_ints(sizes)).unwrap_or_default();
    let mut rest = all.iter().copied();
    sizes
        .into_iter()
        .map(|size| rest.by_ref().take(usize::try_from(size).unwrap_or(0)).collect())
        .collect()
}
