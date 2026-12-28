//! Reads operations by their format.

use super::super::{Kind, OpReader, Operand, ParsedOp, parse_type};
use super::{Declared, FormatState, unit_anchor, unit_attr};
use crate::body::{BlockId, OpState, Place, RegionId};
use crate::context::Context;
use crate::data::{Attr, AttrData, OpName, Str, Type};
use crate::declare::format::{Element, Group, TypeSource};
use crate::declare::{AttrSlot, Condition, Count, Derived, Shape, Subject};
use crate::dialect::Trait;
use crate::location::{Checked, Diagnostic};

impl<'a> OpReader<'a> {
    /// Reads an operation by its declared format, after its name, which begins at `at`.
    pub(in crate::text) fn by_format(
        &mut self,
        name: OpName,
        op: &mut ParsedOp,
        at: usize,
    ) -> Checked {
        let cx = self.text.context();
        let Some(declared) = Declared::of(cx, name) else {
            let message = format!("'{}' op has no custom assembly form", cx.op_name(name));
            return self.text.refuse(message);
        };
        let shape = declared.shape;
        let mut state = FormatState {
            operands: vec![Vec::new(); shape.operands.len()],
            group_sizes: vec![Vec::new(); shape.operands.len()],
            operand_types: vec![Vec::new(); shape.operands.len()],
            result_types: vec![Vec::new(); shape.results.len()],
            regions: vec![Vec::new(); shape.regions.len()],
            successors: vec![Vec::new(); shape.successors.len()],
            places: vec![at; shape.operands.len()],
            all_operands_at: at,
            ..FormatState::default()
        };
        self.elements(&declared.format.elements, declared, &mut state, op)?;
        op.regions.extend(state.regions.iter().flatten().copied());
        op.successors.extend(state.successors.iter().flatten().copied());
        self.finish_segments(declared, &state, op);
        self.finish_types(declared, &mut state, op)
    }
    fn elements(
        &mut self,
        elements: &[Element],
        declared: Declared<'_>,
        state: &mut FormatState<'a>,
        op: &mut ParsedOp,
    ) -> Checked {
        for element in elements {
            // An attribute that can be missing is read only if it is there. In a group it has to be.
            let can_miss =
                matches!(element, Element::Attr(at) if declared.shape.attrs[*at].optional);
            if !can_miss || self.group_is_next(element, declared) {
                self.element(element, declared, state, op)?;
            }
        }
        Ok(())
    }
    fn element(
        &mut self,
        element: &Element,
        declared: Declared<'_>,
        state: &mut FormatState<'a>,
        op: &mut ParsedOp,
    ) -> Checked {
        let shape = declared.shape;
        match element {
            Element::Literal(text) => self.text.literal(text),
            Element::Attr(at) => self.attr_slot(&shape.attrs[*at], false, declared, op),
            Element::Qualified(inner) => match &**inner {
                Element::Attr(at) => self.attr_slot(&shape.attrs[*at], true, declared, op),
                inner => self.element(inner, declared, state, op),
            },
            Element::AttrDict { keyword } => self.attr_dict(*keyword, declared, op),
            Element::PropDict => self.prop_dict(declared, op),
            Element::Group(group) => self.group(group, declared, state, op),
            Element::Clauses(clauses) => self.clauses(clauses, declared, state, op),
            _ => self.type_part(element, declared, state, op),
        }
    }
    /// Reads types, or a part with a syntax of its own.
    fn type_part(
        &mut self,
        element: &Element,
        declared: Declared<'_>,
        state: &mut FormatState<'a>,
        op: &mut ParsedOp,
    ) -> Checked {
        let shape = declared.shape;
        match element {
            Element::Type(of) => self.types_slot(of, shape, state),
            Element::FunctionType(inputs, results) => {
                self.function_type(inputs, results, shape, state)
            }
            Element::Custom(name, parts) => {
                let directive = declared.dialect.directive(name);
                let Some(read) = directive.and_then(|directive| directive.read) else {
                    return self.text.refuse(format!("custom<{name}> isn't supported yet"));
                };
                let place = self.text.place();
                parts.iter().for_each(|part| state.set_place(part, place));
                read(self, parts, state, op)
            }
            _ => self.body_part(element, declared, state, op),
        }
    }
    fn function_type(
        &mut self,
        inputs: &Element,
        results: &Element,
        shape: &Shape,
        state: &mut FormatState<'a>,
    ) -> Checked {
        let at = self.text.place();
        let (from, to) = match self.text.signature()? {
            Ok(signature) => signature,
            Err(ty) => {
                let function = Condition::Plain(crate::declare::condition::Kind::Function);
                return self.text.wrong_type(at, &function, ty);
            }
        };
        self.set_types(inputs, from, shape, state, at)?;
        self.set_types(results, to, shape, state, at)
    }
    /// Reads operands, regions or blocks to jump to.
    fn body_part(
        &mut self,
        element: &Element,
        declared: Declared<'_>,
        state: &mut FormatState<'a>,
        op: &mut ParsedOp,
    ) -> Checked {
        let shape = declared.shape;
        match element {
            Element::Operand(at) => self.operand_slot(*at, shape, state)?,
            Element::Operands => {
                state.all_operands_at = self.text.place();
                state.all_operands = self.operands()?;
            }
            Element::Region(at) => {
                state.regions[*at] = self.region_slot(shape.regions[*at].many, declared)?;
            }
            Element::Regions => op.regions.extend(self.region_slot(true, declared)?),
            Element::Successor(at) => {
                state.successors[*at] = self.successor_slot(shape.successors[*at].many)?;
            }
            Element::Successors => op.successors.extend(self.successor_slot(true)?),
            _ => {}
        }
        Ok(())
    }
    fn clauses(
        &mut self,
        clauses: &[(String, Vec<Element>)],
        declared: Declared<'_>,
        state: &mut FormatState<'a>,
        op: &mut ParsedOp,
    ) -> Checked {
        let mut seen = vec![false; clauses.len()];
        loop {
            let next = clauses.iter().position(|clause| self.text.sees(&clause.0));
            let Some(next) = next else { return Ok(()) };
            self.text.advance();
            let (word, parts) = &clauses[next];
            if std::mem::replace(&mut seen[next], true) {
                let message = format!(
                    "`{word}` clause can appear at most once in the expansion of the oilist \
                     directive"
                );
                return Err(self.refuse_op(&message));
            }
            match unit_attr(parts, declared.shape) {
                Some(slot) => op.set_unit(self.text.context(), slot),
                None => self.elements(parts, declared, state, op)?,
            }
        }
    }
    fn group(
        &mut self,
        group: &Group,
        declared: Declared<'_>,
        state: &mut FormatState<'a>,
        op: &mut ParsedOp,
    ) -> Checked {
        let then = Group::to_read(&group.then);
        let is_there = self.group_is_next(&then[0], declared);
        let parts = match is_there {
            true => &then[usize::from(self.group_begins(&then[0], declared, op)?)..],
            false => Group::to_read(&group.otherwise),
        };
        // A unit attribute that decides on the group isn't written itself.
        let elided = unit_anchor(group, declared.shape);
        if let Some((slot, _)) = elided
            && is_there != group.inverted
        {
            op.set_unit(self.text.context(), slot);
        }
        for element in parts {
            if elided.is_none_or(|(_, anchor)| anchor != element) {
                self.element(element, declared, state, op)?;
            }
        }
        Ok(())
    }
    /// Reads the first element of a group if it is a word or a property. Any other is read like the
    /// rest of the group.
    fn group_begins(
        &mut self,
        first: &Element,
        declared: Declared<'_>,
        op: &mut ParsedOp,
    ) -> Checked<bool> {
        match first {
            Element::Literal(_) => self.text.advance(),
            Element::Attr(at) => {
                let slot = &declared.shape.attrs[*at];
                let Some(property) = &slot.constraint.property else { return Ok(false) };
                let value = self.text.property_slot(slot, property, declared.dialect, true)?;
                op.own.push((self.text.context().str(&slot.name), value));
            }
            _ => return Ok(false),
        }
        Ok(true)
    }
    /// Whether a group that begins with this element is there.
    fn group_is_next(&self, first: &Element, declared: Declared<'_>) -> bool {
        match first {
            Element::Literal(text) => self.text.sees(text),
            Element::Attr(at) => {
                let slot = &declared.shape.attrs[*at];
                if let Some(property) = &slot.constraint.property {
                    return self.text.sees_property(property, declared.dialect);
                }
                match &slot.constraint.condition {
                    Condition::Enum(name) => {
                        let word = self.text.sees_word().then(|| self.text.spelling());
                        let cases = declared.dialect.cases(name);
                        self.text.token.kind == Kind::String
                            || word
                                .zip(cases)
                                .is_some_and(|(word, cases)| cases.number(word).is_some())
                    }
                    _ if slot.constraint.is_symbol_name() => self.text.token.kind == Kind::At,
                    _ if slot.constraint.is_numbers() => self.text.sees("["),
                    _ if slot.constraint.declared().is_some() => {
                        self.text.sees("<") || self.text.token.kind == Kind::Hash
                    }
                    _ => self.text.sees_attr(),
                }
            }
            Element::Operand(_) | Element::Operands => match first {
                Element::Operand(at)
                    if matches!(declared.shape.operands[*at].count, Count::Groups(_)) =>
                {
                    self.text.sees("(")
                }
                _ => self.text.token.kind == Kind::Percent,
            },
            Element::Region(_) | Element::Regions => self.text.sees("{"),
            Element::Successor(_) | Element::Successors => self.text.token.kind == Kind::Caret,
            Element::Type(_) => self.text.sees_type(),
            Element::FunctionType(..) => self.text.sees("("),
            Element::Custom(name, _) => {
                let directive = declared.dialect.directive(name);
                directive
                    .and_then(|directive| directive.is_next)
                    .is_none_or(|is_next| is_next(self))
            }
            Element::Qualified(inner) => self.group_is_next(inner, declared),
            _ => false,
        }
    }

    // ---- Parts ----------------------------------------------------------------------------------

    fn attr_slot(
        &mut self,
        slot: &AttrSlot,
        qualified: bool,
        declared: Declared<'_>,
        op: &mut ParsedOp,
    ) -> Checked {
        let cx = self.text.context();
        let constraint = &slot.constraint;
        if let Some(property) = &constraint.property {
            let value = self.text.property_slot(slot, property, declared.dialect, false)?;
            op.own.push((cx.str(&slot.name), value));
            return Ok(());
        }
        let at = self.text.place();
        let value = if let Condition::Enum(name) = &constraint.condition {
            self.enum_attr(slot, name, declared)?
        } else if constraint.is_symbol_name() {
            let Some(name) = self.optional_symbol_name() else {
                return self.text.refuse("expected valid '@'-identifier for symbol name");
            };
            cx.string(cx.text(name))
        } else if constraint.is_numbers() && self.text.token.kind != Kind::Hash {
            self.text.numbers(constraint.number_type(cx))?
        } else if let Some((dialect, name)) = constraint.declared().filter(|_| !qualified) {
            self.text.short_attr(dialect, name, None)?
        } else {
            let ty = constraint.only_type.as_deref().map(|text| parse_type(cx, text));
            self.text.attr_of(ty.transpose()?)?
        };
        if !matches!(constraint.condition, Condition::Enum(_))
            && !constraint.is_of_kind(cx, Subject::Attr(value))
        {
            return self.text.refuse_at(at, "invalid kind of attribute specified");
        }
        op.attrs.push((cx.str(&slot.name), value));
        Ok(())
    }
    /// Reads the name of a case, which is kept as its number.
    fn enum_attr(&mut self, slot: &AttrSlot, name: &str, declared: Declared<'_>) -> Checked<Attr> {
        let at = self.text.place();
        let Some(cases) = declared.dialect.cases(name) else {
            return self.text.refuse(format!("the enum '{name}' isn't declared"));
        };
        let word = self.text.sees_word().then(|| self.text.spelling());
        let text = match word.filter(|word| cases.number(word).is_some()) {
            Some(word) => {
                self.text.advance();
                word.to_owned()
            }
            None => match self.text.accept_string() {
                Some(text) => text,
                None => {
                    let names: Vec<_> = cases.cases.iter().map(|case| case.0.as_str()).collect();
                    return self.text.refuse_at(at, format!(
                        "expected string or keyword containing one of the following enum values \
                         for attribute '{}' [{}]",
                        slot.name,
                        names.join(", ")
                    ));
                }
            },
        };
        let Some(number) = cases.number(&text) else {
            let message = format!("invalid {} attribute specification: \"{text}\"", slot.name);
            return self.text.refuse_at(at, message);
        };
        let cx = self.text.context();
        Ok(cx.int(cx.int_type(cases.width), number))
    }
    fn operand_slot(&mut self, at: usize, shape: &Shape, state: &mut FormatState<'a>) -> Checked {
        state.places[at] = self.text.place();
        state.operands[at] = match shape.operands[at].count {
            Count::One => vec![self.operand()?],
            Count::Optional if self.text.token.kind == Kind::Percent => vec![self.operand()?],
            Count::Optional => Vec::new(),
            Count::Many => self.operands()?,
            Count::Groups(_) => self.operand_groups(&mut state.group_sizes[at])?,
        };
        Ok(())
    }
    /// Reads `(%a, %b), (%c)` and keeps the size of each group.
    fn operand_groups(&mut self, sizes: &mut Vec<i32>) -> Checked<Vec<Operand<'a>>> {
        let mut all = Vec::new();
        while self.text.accept("(") {
            let group = self.operands()?;
            self.text.literal(")")?;
            sizes.push(i32::try_from(group.len()).unwrap_or(i32::MAX));
            all.extend(group);
            if !self.text.accept(",") {
                break;
            }
        }
        Ok(all)
    }
    /// Reads one region, or any number of them with commas between them.
    fn region_slot(&mut self, many: bool, declared: Declared<'_>) -> Checked<Vec<RegionId>> {
        let mut regions = Vec::new();
        if many && !self.text.sees("{") {
            return Ok(regions);
        }
        loop {
            let region = self.region(false)?;
            self.end_region(region, declared);
            regions.push(region);
            if !many || !self.text.accept(",") {
                return Ok(regions);
            }
        }
    }
    /// Puts what the text leaves out at the end of a region.
    fn end_region(&mut self, region: RegionId, declared: Declared<'_>) {
        if let Some(end) = declared.implicit_end() {
            return self.ensure_end(region, end);
        }
        let single = declared.def.has(Trait::SingleBlock);
        if single && self.body().entry(region).is_none() {
            self.body().append_block(region);
        }
    }
    /// Makes sure that a region has a block, and that the block ends with an operation that ends
    /// blocks. If it doesn't, one with this name and without operands is put there.
    pub fn ensure_end(&mut self, region: RegionId, end: &str) {
        let cx = self.text.context();
        let loc = self.op_loc();
        let body = self.body();
        let block = body.last_block(region).unwrap_or_else(|| body.append_block(region));
        // An operation that nobody declared doesn't count as an end, as in MLIR.
        let is_end = |op| body.op(op).def(cx).is_some_and(|def| def.has(Trait::Terminator));
        if body.last_op(block).is_some_and(is_end) {
            return;
        }
        let mut end = OpState::new(cx.name(end), loc);
        // The end of `scf.forall` has a region of its own, with a block that is empty at first.
        let shape = cx.op_def(end.name).and_then(|def| def.shape.as_deref());
        let regions = shape.map_or(&[][..], |shape| &shape.regions);
        for _ in regions.iter().filter(|region| !region.many) {
            let region = body.new_region();
            body.append_block(region);
            end = end.region(region);
        }
        body.insert(end, Place::End(block));
    }
    fn successor_slot(&mut self, many: bool) -> Checked<Vec<BlockId>> {
        let mut blocks = Vec::new();
        if many && self.text.token.kind != Kind::Caret {
            return Ok(blocks);
        }
        loop {
            blocks.push(self.successor()?);
            if !many || !self.text.accept(",") {
                return Ok(blocks);
            }
        }
    }
    fn attr_dict(&mut self, keyword: bool, declared: Declared<'_>, op: &mut ParsedOp) -> Checked {
        let cx = self.text.context();
        let at = self.text.place();
        let before = op.attrs.len();
        self.optional_dict(keyword, op)?;
        let given = &op.attrs[before..];
        let find = |slot: &AttrSlot| {
            let mut given = given.iter().filter(|_| slot.constraint.property.is_none());
            given.find(|entry| cx.text(entry.0) == slot.name).map(|entry| entry.1)
        };
        match declared.shape.wrong_attr(cx, &find, Some(declared.dialect)) {
            None => Ok(()),
            Some(message) => {
                self.text.refuse_at(at, format!("'{}' op {message}", declared.def.name))
            }
        }
    }
    /// Reads `<{...}>`, the properties that the format writes nowhere else.
    fn prop_dict(&mut self, declared: Declared<'_>, op: &mut ParsedOp) -> Checked {
        let cx = self.text.context();
        let mut given = Attr::EMPTY;
        if self.text.accept("<") {
            given = self.text.attr()?;
            self.text.literal(">")?;
        }
        let kept = kept_properties(cx, declared, given).map_err(|message| {
            let (given, name) = (cx.show_attr(given), &declared.def.name);
            let message = format!("invalid properties {given} for op {name}: {message}");
            Diagnostic::error(self.op_loc(), message)
        })?;
        op.own.extend(kept);
        Ok(())
    }

    // ---- Types ----------------------------------------------------------------------------------

    fn types_slot(&mut self, of: &Element, shape: &Shape, state: &mut FormatState<'a>) -> Checked {
        let at = self.text.place();
        let count = match of {
            Element::Operand(slot) => &shape.operands[*slot].count,
            Element::Result(slot) => &shape.results[*slot].count,
            Element::Qualified(inner) => return self.types_slot(inner, shape, state),
            _ => &Count::Many,
        };
        let types = match count {
            Count::One => vec![self.type_slot(of, shape)?],
            Count::Optional if self.text.sees_type() => vec![self.text.ty()?],
            Count::Optional => Vec::new(),
            Count::Many if self.text.sees_type() => self.text.types()?,
            Count::Many => Vec::new(),
            Count::Groups(_) => self.type_groups()?,
        };
        self.set_types(of, types, shape, state, at)
    }
    /// Reads `(i32, i32), (f32)`.
    fn type_groups(&mut self) -> Checked<Vec<Type>> {
        let mut all = Vec::new();
        while self.text.accept("(") {
            if !self.text.sees(")") {
                all.extend(self.text.types()?);
            }
            self.text.literal(")")?;
            if !self.text.accept(",") {
                break;
            }
        }
        Ok(all)
    }
    /// Reads the type of one value, which can leave out the dialect and name of a declared one.
    fn type_slot(&mut self, of: &Element, shape: &Shape) -> Checked<Type> {
        let constraint = match of {
            Element::Operand(slot) => &shape.operands[*slot].constraint,
            Element::Result(slot) => &shape.results[*slot].constraint,
            _ => return self.text.ty(),
        };
        let at = self.text.place();
        let ty = match constraint.declared() {
            Some((dialect, name)) => self.text.short_type(dialect, name)?,
            None => self.text.ty()?,
        };
        match &constraint.class {
            Some(class) if !constraint.is_of_kind(self.text.context(), Subject::Type(ty)) => {
                self.text.wrong_type(at, class, ty)
            }
            _ => Ok(ty),
        }
    }
    /// Gives types that were read to what they are for.
    fn set_types(
        &mut self,
        of: &Element,
        types: Vec<Type>,
        shape: &Shape,
        state: &mut FormatState<'a>,
        at: usize,
    ) -> Checked {
        let (into, count) = match of {
            Element::Operand(slot) => {
                (&mut state.operand_types[*slot], &shape.operands[*slot].count)
            }
            Element::Result(slot) => (&mut state.result_types[*slot], &shape.results[*slot].count),
            Element::Operands => (&mut state.all_operand_types, &Count::Many),
            _ => (&mut state.all_result_types, &Count::Many),
        };
        if *count == Count::One && types.len() != 1 {
            return self.text.refuse_at(at, "expected single type");
        }
        *into = types;
        Ok(())
    }
    /// Notes how many operands and results each name got.
    fn finish_segments(
        &mut self,
        declared: Declared<'_>,
        state: &FormatState<'a>,
        op: &mut ParsedOp,
    ) {
        let cx = self.text.context();
        let size = |len: usize| i32::try_from(len).unwrap_or(i32::MAX);
        let mut add =
            |name: &str, sizes: &[i32]| op.attrs.push((cx.str(name), cx.i32_array(sizes)));
        let shape = declared.shape;
        if shape.has(Trait::OperandSegments) && !declared.format.has(&Element::Operands) {
            let sizes: Vec<_> = state.operands.iter().map(|all| size(all.len())).collect();
            add("operandSegmentSizes", &sizes);
        }
        for (slot, sizes) in shape.operands.iter().zip(&state.group_sizes) {
            if let Count::Groups(name) = &slot.count {
                add(name, sizes);
            }
        }
        if shape.has(Trait::ResultSegments) && !declared.format.has_all_result_types() {
            let sizes: Vec<_> = state.result_types.iter().map(|all| size(all.len())).collect();
            add("resultSegmentSizes", &sizes);
        }
    }
    fn finish_types(
        &mut self,
        declared: Declared<'_>,
        state: &mut FormatState<'a>,
        op: &mut ParsedOp,
    ) -> Checked {
        let format = declared.format;
        for source in format.result_types.iter().chain(&format.operand_types) {
            self.check_source(source, declared, state)?;
        }
        let infers = format.result_types.contains(&TypeSource::Inferred);
        if format.has_all_result_types() {
            op.results.extend(state.all_result_types.iter().copied());
        } else if !infers {
            for (source, written) in format.result_types.iter().zip(&state.result_types) {
                op.results.extend(self.source_types(source, written, declared, state, op)?);
            }
        }
        self.finish_operands(declared, state, op)?;
        if !infers {
            return Ok(());
        }
        let Some(infer) = &declared.def.infer else {
            let message = format!("the result types of '{}' can't be inferred", declared.def.name);
            return Err(self.refuse_op(&message));
        };
        let results = infer(self, op)?;
        op.results.extend(results);
        Ok(())
    }
    fn finish_operands(
        &mut self,
        declared: Declared<'_>,
        state: &FormatState<'a>,
        op: &mut ParsedOp,
    ) -> Checked {
        let format = declared.format;
        let in_one_place = format.has(&Element::Operands);
        if format.has_all_operand_types() {
            let operands: Vec<_> = state.operands.iter().flatten().copied().collect();
            let all = if in_one_place { &state.all_operands } else { &operands };
            let at = self.text.loc_at(state.all_operands_at);
            return self.resolve_all(all, &state.all_operand_types, at, op);
        }
        let mut all_types = Vec::new();
        for (at, slot) in declared.shape.operands.iter().enumerate() {
            let (source, operands) = (&format.operand_types[at], &state.operands[at]);
            if slot.count == Count::Optional && operands.is_empty() && !in_one_place {
                continue;
            }
            let types = self.source_types(source, &state.operand_types[at], declared, state, op)?;
            if in_one_place {
                all_types.extend(types);
                continue;
            }
            // One type that is known stands for all of them.
            let one_for_all = !matches!(source, TypeSource::Written) && types.len() == 1;
            let types = if one_for_all { vec![types[0]; operands.len()] } else { types };
            self.resolve_all(operands, &types, self.text.loc_at(state.places[at]), op)?;
        }
        if in_one_place {
            let at = self.text.loc_at(state.all_operands_at);
            return self.resolve_all(&state.all_operands, &all_types, at, op);
        }
        Ok(())
    }
    fn source_types(
        &self,
        source: &TypeSource,
        written: &[Type],
        declared: Declared<'_>,
        state: &FormatState<'a>,
        op: &ParsedOp,
    ) -> Checked<Vec<Type>> {
        let cx = self.text.context();
        match source {
            TypeSource::Written | TypeSource::Inferred => Ok(written.to_vec()),
            TypeSource::Only(text) => parse_type(cx, text).map(|ty| vec![ty]),
            TypeSource::From(from, by) => {
                let known = match from {
                    Element::Operand(at) => state.operand_types[*at].clone(),
                    Element::Result(at) => state.result_types[*at].clone(),
                    Element::Attr(at) => {
                        let value = op.attr(cx, &declared.shape.attrs[*at].name);
                        value.and_then(|value| cx.attr_type(value)).into_iter().collect()
                    }
                    _ => return Ok(Vec::new()),
                };
                Ok(by.of(cx, &known).unwrap_or_default())
            }
        }
    }
    /// Checks a type from which another follows, which may not work for a wrong one.
    fn check_source(
        &self,
        source: &TypeSource,
        declared: Declared<'_>,
        state: &FormatState<'a>,
    ) -> Checked {
        let (types, slot) = match source {
            TypeSource::From(_, Derived::Same) => return Ok(()),
            TypeSource::From(Element::Operand(at), _) => {
                (&state.operand_types[*at], &declared.shape.operands[*at])
            }
            TypeSource::From(Element::Result(at), _) => {
                (&state.result_types[*at], &declared.shape.results[*at])
            }
            _ => return Ok(()),
        };
        let cx = self.text.context();
        let (dialect, constraint) = (Some(declared.dialect), &slot.constraint);
        let holds = |&&ty: &&Type| constraint.condition.holds_in(cx, dialect, Subject::Type(ty));
        let Some(&wrong) = types.iter().find(|ty| !holds(ty)) else { return Ok(()) };
        let (want, got) = (&constraint.summary, cx.quoted(wrong));
        Err(self.refuse_op(&format!("'{}' must be {want}, but got {got}", slot.name)))
    }
}

/// The properties in `<{...}>`, or what is wrong with them.
fn kept_properties(
    cx: &Context,
    declared: Declared<'_>,
    given: Attr,
) -> Result<Vec<(Str, Attr)>, String> {
    let AttrData::Dict(entries) = cx.attr_data(given) else {
        return Err("expected DictionaryAttr to set properties".to_owned());
    };
    let slots = declared.shape.attrs.iter().enumerate();
    let slots = slots.filter(|(at, _)| !declared.format.has(&Element::Attr(*at)));
    let slots: Vec<_> = slots.map(|(_, slot)| slot).collect();
    let mut kept = Vec::new();
    for slot in &slots {
        let name = &slot.name;
        match cx.entry(given, name) {
            None if slot.optional || slot.default.is_some() => {}
            None => {
                return Err(format!(
                    "expected key entry for {name} in DictionaryAttr to set Properties."
                ));
            }
            Some(value) => kept.push((cx.str(name), slot.kept(cx, declared.dialect, value)?)),
        }
    }
    let is_known = |name: &str| slots.iter().any(|slot| slot.name == name);
    match entries.iter().map(|entry| cx.text(entry.0)).find(|name| !is_known(name)) {
        Some(unknown) => Err(format!("unknown key '{unknown}' when parsing properties dictionary")),
        None => Ok(kept),
    }
}
