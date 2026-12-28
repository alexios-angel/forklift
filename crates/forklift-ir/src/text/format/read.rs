//! Reads operations by their format.

use super::super::{Kind, OpReader, Operand, ParsedOp, parse_type};
use super::{Declared, FormatState, unit_anchor, unit_attr};
use crate::body::{BlockId, OpState, Place, RegionId};
use crate::data::{Attr, Type};
use crate::declare::format::{Element, Group, TypeSource};
use crate::declare::{AttrSlot, Condition, Count, Derived, Shape, Slot, Subject};
use crate::dialect::{Dialect, OpDef, Trait};
use crate::location::Checked;

impl<'a> OpReader<'a> {
    /// Reads an operation by its declared format, after its name.
    pub(in crate::text) fn by_format(&mut self, def: &OpDef, op: &mut ParsedOp) -> Checked {
        let cx = self.text.context();
        let Some(declared) = Declared::of(cx, def) else {
            return self.text.fail(format!("'{}' op has no custom assembly form", def.name));
        };
        let shape = declared.shape;
        let mut state = FormatState {
            operands: vec![Vec::new(); shape.operands.len()],
            group_sizes: vec![Vec::new(); shape.operands.len()],
            operand_types: vec![Vec::new(); shape.operands.len()],
            result_types: vec![Vec::new(); shape.results.len()],
            regions: vec![Vec::new(); shape.regions.len()],
            successors: vec![Vec::new(); shape.successors.len()],
            places: vec![self.text.place(); shape.operands.len()],
            ..FormatState::default()
        };
        let at = self.text.place();
        self.elements(&declared.format.elements, declared, &mut state, op)?;
        op.regions.extend(state.regions.iter().flatten().copied());
        op.successors.extend(state.successors.iter().flatten().copied());
        self.finish_segments(declared, &state, op);
        self.finish_types(declared, &mut state, op, at)
    }
    fn elements(
        &mut self,
        elements: &[Element],
        declared: Declared<'_>,
        state: &mut FormatState<'a>,
        op: &mut ParsedOp,
    ) -> Checked {
        elements.iter().try_for_each(|element| self.element(element, declared, state, op))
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
            Element::Literal(text) => self.text.expect(text, &format!("expected '{text}'")),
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
                    return self.text.fail(format!("custom<{name}> isn't supported yet"));
                };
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
        let (from, to) = self.text.signature()?;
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
            Element::Operands => state.all_operands = self.operands()?,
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
            let at = self.text.place();
            let next = clauses.iter().position(|clause| self.text.sees(&clause.0));
            let Some(next) = next else { return Ok(()) };
            self.text.advance();
            let (word, parts) = &clauses[next];
            if std::mem::replace(&mut seen[next], true) {
                let message = format!(
                    "`{word}` clause can appear at most once in the expansion of the oilist \
                     directive"
                );
                return self.text.fail_at(at, message);
            }
            match unit_attr(parts, declared.shape) {
                Some(slot) => op.attrs.push((self.text.context().str(&slot.name), Attr::UNIT)),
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
        let cx = self.text.context();
        let then = Group::to_read(&group.then);
        let first_is_read = !matches!(then[0], Element::Literal(_));
        let is_there = self.group_is_next(&then[0], declared);
        if is_there && !first_is_read {
            self.text.advance();
        }
        // A unit attribute that decides on the group isn't written itself.
        let elided = unit_anchor(group, declared.shape);
        if let Some((slot, _)) = elided
            && is_there != group.inverted
        {
            op.attrs.push((cx.str(&slot.name), Attr::UNIT));
        }
        let parts = if is_there { then } else { Group::to_read(&group.otherwise) };
        let skipped = usize::from(is_there && !first_is_read);
        for element in &parts[skipped..] {
            if elided.is_none_or(|(_, anchor)| anchor != element) {
                self.element(element, declared, state, op)?;
            }
        }
        Ok(())
    }
    /// Whether a group that begins with this element is there.
    fn group_is_next(&self, first: &Element, declared: Declared<'_>) -> bool {
        match first {
            Element::Literal(text) => self.text.sees(text),
            Element::Attr(at) => {
                let slot = &declared.shape.attrs[*at];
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
        let at = self.text.place();
        let value = if let Condition::Enum(name) = &constraint.condition {
            self.enum_attr(slot, name, declared)?
        } else if constraint.is_symbol_name() {
            let Some(name) = self.optional_symbol_name() else {
                return self.text.wrong_token("expected valid '@'-identifier for symbol name");
            };
            cx.string(cx.text(name))
        } else if constraint.is_numbers() && self.text.sees("[") {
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
            return self.text.fail_at(at, "invalid kind of attribute specified");
        }
        op.attrs.push((cx.str(&slot.name), value));
        Ok(())
    }
    /// Reads the name of a case, which is kept as its number.
    fn enum_attr(&mut self, slot: &AttrSlot, name: &str, declared: Declared<'_>) -> Checked<Attr> {
        let at = self.text.place();
        let Some(cases) = declared.dialect.cases(name) else {
            return self.text.fail(format!("the enum '{name}' isn't declared"));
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
                    return self.text.fail_at(at, format!(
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
            return self.text.fail_at(at, message);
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
            self.text.expect(")", "expected ')'")?;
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
        let block = body.entry(region).unwrap_or_else(|| body.append_block(region));
        let is_end = |op| body.op(op).def(cx).is_none_or(|def| def.has(Trait::Terminator));
        if !body.last_op(block).is_some_and(is_end) {
            body.insert(OpState::new(cx.name(end), loc), Place::End(block));
        }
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
        let find = |name: &str| given.iter().find(|entry| cx.text(entry.0) == name).map(|e| e.1);
        match declared.shape.wrong_attr(cx, &find, Some(declared.dialect)) {
            None => Ok(()),
            Some(message) => self.text.fail_at(at, format!("'{}' op {message}", declared.def.name)),
        }
    }
    fn prop_dict(&mut self, declared: Declared<'_>, op: &mut ParsedOp) -> Checked {
        if !self.text.accept("<") {
            return Ok(());
        }
        let cx = self.text.context();
        let at = self.text.place();
        let given = self.text.dict()?;
        self.text.expect(">", "expected '>'")?;
        let is_known = |name: &str| declared.def.properties.iter().any(|known| known == name);
        if let Some(unknown) = given.iter().map(|entry| cx.text(entry.0)).find(|n| !is_known(n)) {
            let message = format!("unknown key '{unknown}' when parsing properties dictionary");
            return self.text.fail_at(at, message);
        }
        op.attrs.extend(given);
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
            self.text.expect(")", "expected ')'")?;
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
        if constraint.is_of_kind(self.text.context(), Subject::Type(ty)) {
            return Ok(ty);
        }
        self.text.fail_at(at, "invalid kind of type specified")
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
            return self.text.fail_at(at, "expected single type");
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
        at: usize,
    ) -> Checked {
        let (shape, format) = (declared.shape, declared.format);
        let infers = format.result_types.contains(&TypeSource::Inferred);
        if format.has_all_result_types() {
            op.results.extend(state.all_result_types.iter().copied());
        } else if !infers {
            for slot in 0..shape.results.len() {
                let written = &state.result_types[slot];
                let types =
                    self.source_types(&format.result_types[slot], written, declared, state, op)?;
                op.results.extend(types);
            }
        }
        self.finish_operands(declared, state, op, at)?;
        if !infers {
            return Ok(());
        }
        let Some(infer) = &declared.def.infer else {
            let message = format!("the result types of '{}' can't be inferred", declared.def.name);
            return self.text.fail_at(at, message);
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
        at: usize,
    ) -> Checked {
        let format = declared.format;
        let in_one_place = format.has(&Element::Operands);
        let operands: Vec<_> = state.operands.iter().flatten().copied().collect();
        if format.has_all_operand_types() {
            let all = if in_one_place { &state.all_operands } else { &operands };
            return self.resolve_all(all, &state.all_operand_types, at, op);
        }
        let mut all_types = Vec::new();
        for slot in 0..declared.shape.operands.len() {
            let source = &format.operand_types[slot];
            let types =
                self.source_types(source, &state.operand_types[slot], declared, state, op)?;
            if in_one_place {
                all_types.extend(types);
                continue;
            }
            let operands = &state.operands[slot];
            // One type that is known stands for all of them.
            let one_for_all = !matches!(source, TypeSource::Written) && types.len() == 1;
            let types = if one_for_all { vec![types[0]; operands.len()] } else { types };
            self.resolve_all(operands, &types, state.places[slot], op)?;
        }
        if in_one_place {
            self.resolve_all(&state.all_operands, &all_types, at, op)
        } else {
            Ok(())
        }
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
                let (known, slot) = match from {
                    Element::Operand(at) => {
                        (state.operand_types[*at].clone(), Some(&declared.shape.operands[*at]))
                    }
                    Element::Result(at) => {
                        (state.result_types[*at].clone(), Some(&declared.shape.results[*at]))
                    }
                    Element::Attr(at) => {
                        let ty = op.attr(cx, &declared.shape.attrs[*at].name);
                        (ty.and_then(|value| cx.attr_type(value)).into_iter().collect(), None)
                    }
                    _ => return Ok(Vec::new()),
                };
                if let Some(slot) = slot.filter(|_| *by != Derived::Same) {
                    self.check_source(&known, slot, declared.dialect)?;
                }
                Ok(by.of(cx, &known).unwrap_or_default())
            }
        }
    }
    /// Checks a type from which another follows, which may not work for a wrong one.
    fn check_source(&self, types: &[Type], slot: &Slot, dialect: &Dialect) -> Checked {
        let cx = self.text.context();
        let (name, constraint) = (&slot.name, &slot.constraint);
        let holds =
            |&&ty: &&Type| constraint.condition.holds_in(cx, Some(dialect), Subject::Type(ty));
        let Some(&wrong) = types.iter().find(|ty| !holds(ty)) else { return Ok(()) };
        let message =
            format!("'{name}' must be {}, but got {}", constraint.summary, cx.show_type(wrong));
        Err(crate::location::Diagnostic::error(self.op_loc(), message))
    }
}
