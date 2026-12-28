//! Checks an operation against its declaration.
//!
//! The order and the messages are those of the code that `mlir-tblgen` generates
//! (`OpDefinitionsGen.cpp`) and of `mlir/lib/IR/Operation.cpp`, of LLVM 23.1.4.

use std::iter;

use super::{
    AttrSlot, BlockPlace, Condition, Constraint, Count, RegionSlot, Rule, Shape, Slot, Subject,
};
use crate::body::{BlockId, OpRef};
use crate::context::Context;
use crate::data::{Attr, AttrData, DYNAMIC, Str, Type, TypeData};
use crate::dialect::{Dialect, Trait};
use crate::location::Checked;

impl Condition {
    /// Whether it holds for something in an operation of a dialect, whose enums it can name.
    #[must_use]
    pub fn holds_in(&self, cx: &Context, dialect: Option<&Dialect>, subject: Subject) -> bool {
        self.holds(cx, subject, &|name, attr| is_case(cx, dialect, name, attr))
    }
}

/// Whether an attribute is an integer of an enum's type and the number of one of its cases.
fn is_case(cx: &Context, dialect: Option<&Dialect>, name: &str, attr: Attr) -> bool {
    let cases = dialect.and_then(|dialect| dialect.enums.iter().find(|cases| cases.name == name));
    let (Some(cases), AttrData::Integer { ty, .. }) = (cases, cx.attr_data(attr)) else {
        return false;
    };
    let Some(value) = cx.as_i64(attr).map(|value| cases.low(value)) else { return false };
    let all = cases.cases.iter().fold(0, |all, case| all | cases.low(case.1));
    let is_one = cases.cases.iter().any(|case| cases.low(case.1) == value);
    *ty == cx.int_type(cases.width) && (is_one || cases.separator.is_some() && value & !all == 0)
}

/// How many of something there have to be.
struct Needed {
    fixed: usize,
    open: bool,
}

impl Needed {
    fn of(open: impl Iterator<Item = bool>) -> Self {
        let mut needed = Self { fixed: 0, open: false };
        for is_open in open {
            if is_open { needed.open = true } else { needed.fixed += 1 }
        }
        needed
    }
    fn fits(&self, count: usize) -> bool {
        if self.open { count >= self.fixed } else { count == self.fixed }
    }
}

impl Shape {
    /// Checks what can be known from the declaration, but not what a region ends with. `around` gives
    /// the operations around it, from the inside out.
    pub(crate) fn check<'a>(
        &self,
        cx: &Context,
        op: OpRef<'_>,
        around: &(impl Iterator<Item = OpRef<'a>> + Clone),
    ) -> Checked {
        self.counts(op).map_or(Ok(()), |message| Err(op.op_error(cx, &message)))?;
        for rule in self.rules.iter().filter(|rule| rule.is_structural()) {
            self.structure(cx, op, rule, around)?;
        }
        let dialect = cx.op_dialect(op.name());
        let attr = |slot: &AttrSlot| op.attr(cx, &slot.name);
        // Those that are missing are looked for first, in the order of their names.
        let is_missing = |slot: &&AttrSlot| slot.is_needed() && attr(slot).is_none();
        if let Some(missing) = self.attrs.iter().filter(is_missing).min_by_key(|slot| &slot.name) {
            return Err(op.op_error(cx, &format!("requires attribute '{}'", missing.name)));
        }
        self.wrong_attr(cx, &attr, dialect)
            .map_or(Ok(()), |message| Err(op.op_error(cx, &message)))?;
        self.values(cx, op, dialect)?;
        for rule in &self.rules {
            self.relation(cx, op, rule)?;
        }
        self.region_sizes(cx, op)?;
        self.successor_places(cx, op)
    }
    /// Checks what holds for the operation as a whole.
    pub(crate) fn check_rest(&self, cx: &Context, op: OpRef<'_>) -> Checked {
        for rule in &self.rules {
            if let Rule::Trait(what) = rule
                && !rule.is_structural()
                && let Some(message) = native(cx, op, *what)
            {
                return Err(op.op_error(cx, &message));
            }
        }
        Ok(())
    }
    /// Checks how each region ends, after all inside is checked.
    pub(crate) fn check_ends(&self, cx: &Context, op: OpRef<'_>) -> Checked {
        let end = self.rules.iter().find_map(|rule| match rule {
            Rule::ImplicitEnd(end) => Some(end),
            _ => None,
        });
        let Some(end) = end else { return Ok(()) };
        for &region in op.regions() {
            let last = op.body.entry(region).and_then(|block| op.body.last_op(block));
            let Some(last) = last.map(|last| cx.op_name(op.body.name(last))) else { continue };
            if last != end {
                let message = format!("expects regions to end with '{end}', found '{last}'");
                let note =
                    format!("in custom textual format, the absence of terminator implies '{end}'");
                return Err(op.op_error(cx, &message).note(op.loc(), note));
            }
        }
        Ok(())
    }
    /// What is wrong with the number of parts.
    fn counts(&self, op: OpRef<'_>) -> Option<String> {
        let regions = Needed::of(self.regions.iter().map(|slot| slot.many));
        let results = Needed::of(self.results.iter().map(|slot| slot.count != Count::One));
        let successors = Needed::of(self.successors.iter().map(|slot| slot.many));
        let operands = Needed::of(self.operands.iter().map(|slot| slot.count != Count::One));
        let more = |needed: &Needed| if needed.open { " or more" } else { "" };
        if !regions.fits(op.regions().len()) {
            return Some(match regions.fixed {
                0 => "requires zero regions".to_owned(),
                1 if !regions.open => "requires one region".to_owned(),
                fixed => format!("expected {fixed}{} regions", more(&regions)),
            });
        }
        if !results.fits(op.results().len()) {
            return Some(match results.fixed {
                0 => "requires zero results".to_owned(),
                1 if !results.open => "requires one result".to_owned(),
                fixed => format!("expected {fixed}{} results", more(&results)),
            });
        }
        let got = op.successors().len();
        if !successors.fits(got) {
            let least = if successors.open { "at least " } else { "" };
            let plural = if successors.fixed == 1 && !successors.open { "" } else { "s" };
            let fixed = successors.fixed;
            return Some(format!("requires {least}{fixed} successor{plural} but found {got}"));
        }
        let got = op.operands().len();
        (!operands.fits(got)).then(|| match operands.fixed {
            0 => "requires zero operands".to_owned(),
            1 if !operands.open => "requires a single operand".to_owned(),
            fixed => format!("expected {fixed}{} operands, but found {got}", more(&operands)),
        })
    }
    fn structure<'a>(
        &self,
        cx: &Context,
        op: OpRef<'_>,
        rule: &Rule,
        around: &(impl Iterator<Item = OpRef<'a>> + Clone),
    ) -> Checked {
        let message = match rule {
            Rule::Trait(what) => structural(cx, op, *what),
            Rule::ImplicitEnd(_) => single_blocks(cx, op),
            Rule::Parent(names) => inside(cx, around.clone().take(1), "parent", names),
            Rule::Ancestor(names) => inside(cx, around.clone(), "ancestor", names),
            _ => None,
        };
        message.map_or(Ok(()), |message| Err(op.op_error(cx, &message)))
    }
    /// What is wrong with the attributes, if something is. The text begins after the operation's
    /// name.
    pub(crate) fn wrong_attr(
        &self,
        cx: &Context,
        attr: &dyn Fn(&AttrSlot) -> Option<Attr>,
        dialect: Option<&Dialect>,
    ) -> Option<String> {
        // What the text gives is kept in the right form. What other code gives may not be.
        let is_kept = |slot: &AttrSlot, value| {
            let Some(property) = &slot.constraint.property else { return true };
            dialect.is_some_and(|dialect| property.kept(cx, dialect, value) == Ok(value))
        };
        let wrong = self.attrs.iter().find(|slot| {
            attr(slot).is_some_and(|value| {
                let condition = &slot.constraint.condition;
                !is_kept(slot, value) || !condition.holds_in(cx, dialect, Subject::Attr(value))
            })
        })?;
        let what = if wrong.constraint.property.is_some() { "property" } else { "attribute" };
        let (name, summary) = (&wrong.name, &wrong.constraint.summary);
        Some(format!("{what} '{name}' failed to satisfy constraint: {summary}"))
    }
    /// Whether the text writes this name as a property. An attribute with the name is another thing.
    pub(crate) fn has_property(&self, name: &str) -> bool {
        self.attrs.iter().any(|slot| slot.name == name && slot.constraint.property.is_some())
    }
    /// The properties that a dictionary gives, or what is wrong with it. As in MLIR, only the kind of
    /// each is looked at. The rest is checked together with the operation.
    pub(crate) fn kept_properties(
        &self,
        cx: &Context,
        dialect: &Dialect,
        given: Attr,
    ) -> Result<Attr, String> {
        let mut changed = Vec::new();
        let of_kind = |is_property: bool| {
            self.attrs.iter().filter(move |slot| slot.constraint.property.is_some() == is_property)
        };
        for slot in of_kind(false).chain(of_kind(true)) {
            let Some(value) = cx.entry(given, &slot.name) else { continue };
            let kept = slot.kept(cx, dialect, value)?;
            if kept != value {
                changed.push((cx.str(&slot.name), kept));
            }
        }
        for (name, want) in self.segments() {
            match cx.entry(given, name).map(|sizes| cx.i32_count(sizes)) {
                None => {}
                Some(Some(got)) if got == want => {}
                Some(Some(got)) => {
                    return Err(format!(
                        "for `{name}`: size mismatch in attribute conversion: {got} vs {want}"
                    ));
                }
                Some(None) => return Err(format!("for `{name}`: expected DenseI32ArrayAttr")),
            }
        }
        if changed.is_empty() {
            return Ok(given);
        }
        let is_same =
            |entry: &&(Str, Attr)| !changed.iter().any(|(name, _): &(Str, Attr)| *name == entry.0);
        let mut entries: Vec<_> = cx.entries(given).iter().filter(is_same).copied().collect();
        entries.extend(changed);
        Ok(cx.dict(entries))
    }
    fn values(&self, cx: &Context, op: OpRef<'_>, dialect: Option<&Dialect>) -> Checked {
        let operands: Vec<_> = op.operand_types().collect();
        let groups = self.operand_groups(cx, op);
        let sizes = Values { slots: &self.operands, types: &operands, kind: "operand" };
        sizes.check(cx, op, dialect, groups)?;
        let results: Vec<_> = op.result_types().collect();
        let groups = self.result_groups(cx, op);
        let sizes = Values { slots: &self.results, types: &results, kind: "result" };
        sizes.check(cx, op, dialect, groups)
    }
    /// Checks what one value's type says about another's.
    fn relation(&self, cx: &Context, op: OpRef<'_>, rule: &Rule) -> Checked {
        let types = |name: &String| self.types_of(cx, op, name).unwrap_or_default();
        let broken = match rule {
            Rule::SameTypes(names) => {
                let all: Vec<_> = names.iter().flat_map(types).collect();
                let differ = all.iter().any(|ty| *ty != all[0]);
                differ.then(|| format!("all of {{{}}} have same type", names.join(", ")))
            }
            Rule::TypesFollow { from, to, by, summary } => {
                let known = types(from);
                // An optional value that isn't there has no type to compare.
                let differ = !known.is_empty() && by.of(cx, &known) != Some(types(to));
                differ.then(|| summary.clone())
            }
            Rule::Trait(Trait::SameInputOutputTensorDims) => (!same_tensor_dims(cx, op))
                .then(|| "input and output have the same tensor dimensions".to_owned()),
            Rule::Trait(Trait::ConditionFitsShape) => (!condition_fits(cx, op))
                .then(|| "condition is signless i1 or has matching shape".to_owned()),
            _ => None,
        };
        broken.map_or(Ok(()), |summary| {
            Err(op.op_error(cx, &format!("failed to verify that {summary}")))
        })
    }
    fn region_sizes(&self, cx: &Context, op: OpRef<'_>) -> Checked {
        let slots = one_for_each(&self.regions, |slot| slot.many, op.regions());
        for (number, (slot, &region)) in slots.enumerate() {
            let count = op.body.region_blocks(region).count();
            if let Some(size) = slot.wrong_size(count) {
                // The importer gives these names to regions that have none in MLIR.
                let name = match slot.name.starts_with("unnamed_") {
                    true => String::new(),
                    false => format!(" ('{}')", slot.name),
                };
                let message = format!("region #{number}{name} failed to verify constraint: {size}");
                return Err(op.op_error(cx, &message));
            }
        }
        Ok(())
    }
    fn successor_places(&self, cx: &Context, op: OpRef<'_>) -> Checked {
        let slots = one_for_each(&self.successors, |slot| slot.many, op.successors());
        // Only those that have to be somewhere are counted.
        let placed = slots.filter(|(slot, _)| slot.place != BlockPlace::Any);
        for (number, (slot, &block)) in placed.enumerate() {
            if let Some(place) = wrong_place(op, slot.place, block) {
                let name = &slot.name;
                let message =
                    format!("successor #{number} ('{name}') failed to verify constraint: {place}");
                return Err(op.op_error(cx, &message));
            }
        }
        Ok(())
    }
}

/// The declaration of each part. One that stands for many is given for all that the others leave.
fn one_for_each<'a, S, P>(
    slots: &'a [S],
    is_many: impl Fn(&S) -> bool + 'a,
    parts: &'a [P],
) -> impl Iterator<Item = (&'a S, &'a P)> {
    let more = (parts.len() + 1).saturating_sub(slots.len());
    let times = move |slot: &'a S| iter::repeat_n(slot, if is_many(slot) { more } else { 1 });
    slots.iter().flat_map(times).zip(parts)
}

/// Where a block to jump to has to be, if it isn't there.
fn wrong_place(op: OpRef<'_>, place: BlockPlace, block: BlockId) -> Option<&'static str> {
    let body = op.body;
    let here = body.block_of(op.id)?;
    let blocks = body.region_blocks(body.region_of(here)?);
    let mut after = blocks.skip_while(|&block| block != here).skip(1);
    match place {
        BlockPlace::Next if after.next() != Some(block) => {
            Some("the fallthrough block (the block immediately following the op's block)")
        }
        BlockPlace::Later if after.all(|later| later != block) => {
            Some("a forward block (a block listed after the op's block)")
        }
        _ => None,
    }
}

impl AttrSlot {
    /// What is kept for an attribute that `<{...}>` gives, or what is wrong with its kind.
    pub(crate) fn kept(
        &self,
        cx: &Context,
        dialect: &Dialect,
        given: Attr,
    ) -> Result<Attr, String> {
        let name = &self.name;
        if let Some(property) = &self.constraint.property {
            let kept = property.kept(cx, dialect, given);
            return kept.map_err(|wrong| format!("for `{name}`: {wrong}"));
        }
        if self.constraint.is_of_kind(cx, Subject::Attr(given)) {
            return Ok(given);
        }
        let given = cx.show_attr(given);
        Err(format!("Invalid attribute `{name}` in property conversion: {given}"))
    }
}

impl RegionSlot {
    /// What the size has to be, if this number of blocks is wrong.
    fn wrong_size(&self, count: usize) -> Option<String> {
        let (least, most) = self.blocks?;
        if count >= least && most.is_none_or(|most| count <= most) {
            return None;
        }
        Some(match most {
            Some(most) if most != least => format!("region with at most {most} blocks"),
            Some(_) => format!("region with {least} blocks"),
            None => format!("region with at least {least} blocks"),
        })
    }
}

impl Rule {
    /// Whether it is about how many parts there are and where, which is checked first.
    fn is_structural(&self) -> bool {
        match self {
            Self::Parent(_) | Self::Ancestor(_) | Self::ImplicitEnd(_) => true,
            Self::Trait(what) => matches!(
                what,
                Trait::OperandSegments
                    | Trait::ResultSegments
                    | Trait::NoRegionArguments
                    | Trait::SingleBlock
            ),
            Self::SameTypes(_) | Self::TypesFollow { .. } => false,
        }
    }
}

/// All operands or all results.
struct Values<'a> {
    slots: &'a [Slot],
    types: &'a [Type],
    kind: &'a str,
}

impl Values<'_> {
    fn check(
        &self,
        cx: &Context,
        op: OpRef<'_>,
        dialect: Option<&Dialect>,
        groups: Option<Vec<std::ops::Range<usize>>>,
    ) -> Checked {
        let kind = self.kind;
        let Some(groups) = groups else {
            return Err(op.op_error(cx, &format!("has a wrong number of {kind}s")));
        };
        for (slot, group) in self.slots.iter().zip(groups) {
            if let Some(message) = self.wrong_group(cx, op, slot, &group) {
                return Err(op.op_error(cx, &message));
            }
            let fits = |&number: &usize| {
                let ty = Subject::Type(self.types[number]);
                slot.constraint.condition.holds_in(cx, dialect, ty)
            };
            if let Some(number) = group.into_iter().find(|number| !fits(number)) {
                let what = described(&slot.constraint, &slot.count);
                let ty = cx.quoted(self.types[number]);
                let message = format!("{kind} #{number} must be {what}, but got {ty}");
                return Err(op.op_error(cx, &message));
            }
        }
        Ok(())
    }
    /// What is wrong with the size of a group, if something is.
    fn wrong_group(
        &self,
        cx: &Context,
        op: OpRef<'_>,
        slot: &Slot,
        group: &std::ops::Range<usize>,
    ) -> Option<String> {
        let (kind, start, count) = (self.kind, group.start, group.len());
        match &slot.count {
            Count::Optional if count > 1 => Some(format!(
                "{kind} group starting at #{start} requires 0 or 1 element, but found {count}"
            )),
            Count::Groups(sizes) => segments(cx, op, sizes, &slot.name, count),
            _ => None,
        }
    }
}

/// What a value has to be, in words.
fn described(constraint: &Constraint, count: &Count) -> String {
    let summary = &constraint.summary;
    match count {
        Count::One | Count::Optional => summary.clone(),
        Count::Many | Count::Groups(_) => format!("variadic of {summary}"),
    }
}

/// What is wrong with an attribute that holds the sizes of groups.
fn segments(cx: &Context, op: OpRef<'_>, attr: &str, kind: &str, total: usize) -> Option<String> {
    let sizes = op.attr(cx, attr).filter(|&sizes| {
        matches!(cx.attr_data(sizes), AttrData::DenseArray { element: Type::I32, .. })
    });
    let Some(sizes) = sizes.and_then(|sizes| cx.as_ints(sizes)) else {
        return Some(format!("requires dense i32 array attribute '{attr}'"));
    };
    if sizes.iter().any(|&size| size < 0) {
        return Some(format!("'{attr}' attribute cannot have negative elements"));
    }
    let sum: i64 = sizes.iter().sum();
    (sum != i64::try_from(total).unwrap_or(-1)).then(|| {
        format!(
            "{kind} count ({total}) does not match with the total size ({sum}) specified in \
             attribute '{attr}'"
        )
    })
}

fn region_arguments(op: OpRef<'_>) -> Option<String> {
    let has_args =
        |&region: &_| op.body.entry(region).is_some_and(|block| !op.body.args(block).is_empty());
    let number = op.regions().iter().position(has_args)?;
    Some(if op.regions().len() > 1 {
        format!("region #{number} should have no arguments")
    } else {
        "region should have no arguments".to_owned()
    })
}

fn single_blocks(cx: &Context, op: OpRef<'_>) -> Option<String> {
    let body = op.body;
    for (number, &region) in op.regions().iter().enumerate() {
        let Some(entry) = body.entry(region) else { continue };
        if body.single_block(region).is_none() {
            return Some(format!("expects region #{number} to have 0 or 1 blocks"));
        }
        let ends = op.def(cx).is_none_or(|def| !def.has(Trait::NoTerminator));
        if ends && body.first_op(entry).is_none() {
            return Some("expects a non-empty block".to_owned());
        }
    }
    None
}

/// What is wrong if no operation around has one of the names.
fn inside<'a>(
    cx: &Context,
    mut around: impl Iterator<Item = OpRef<'a>>,
    who: &str,
    names: &[String],
) -> Option<String> {
    if around.any(|op| names.iter().any(|name| name == cx.op_name(op.name()))) {
        return None;
    }
    let one_of = if names.len() == 1 { "" } else { "to be one of " };
    Some(format!("expects {who} op {one_of}'{}'", names.join(", ")))
}

fn sizes_fit(a: &[i64], b: &[i64]) -> bool {
    let fits = |(&a, &b): (&i64, &i64)| a == b || a == DYNAMIC || b == DYNAMIC;
    a.len() == b.len() && a.iter().zip(b).all(fits)
}

/// Whether two types can be the same shape once all sizes are known.
#[must_use]
pub fn shape_fits(cx: &Context, a: Type, b: Type) -> bool {
    match (cx.element_type(a), cx.element_type(b)) {
        (None, None) => true,
        (Some(_), Some(_)) => match (cx.shape(a), cx.shape(b)) {
            (Some(a), Some(b)) => sizes_fit(a, b),
            _ => true,
        },
        _ => false,
    }
}

/// Whether all of the types can be the same shape.
#[must_use]
pub fn shapes_fit(cx: &Context, types: &[Type]) -> bool {
    let shaped = types.iter().filter(|&&ty| cx.element_type(ty).is_some()).count();
    if shaped == 0 {
        return true;
    }
    let is_scalable = |ty: &&Type| matches!(cx.type_data(**ty), TypeData::Vector { scalable, .. } if scalable.contains(&true));
    let scalable = types.iter().filter(is_scalable).count();
    if shaped != types.len() || scalable != 0 && scalable != types.len() {
        return false;
    }
    let shapes: Vec<_> = types.iter().filter_map(|&ty| cx.shape(ty)).collect();
    shapes.iter().enumerate().all(|(at, a)| shapes[at + 1..].iter().all(|b| sizes_fit(a, b)))
}

fn same_tensor_dims(cx: &Context, op: OpRef<'_>) -> bool {
    let dims = |ty| match cx.type_data(ty) {
        TypeData::Tensor { shape, .. } => &shape[..],
        _ => &[],
    };
    let mut all = op.operand_types().take(1).chain(op.result_types()).map(dims);
    let first = all.next();
    all.all(|other| Some(other) == first)
}

fn condition_fits(cx: &Context, op: OpRef<'_>) -> bool {
    let (Some(condition), Some(result)) = (op.operand_types().next(), op.result_types().next())
    else {
        return true;
    };
    let both_shaped = [condition, result].iter().all(|&ty| cx.element_type(ty).is_some());
    condition == Type::I1 || both_shaped && cx.shape(condition) == cx.shape(result)
}

/// Checks the traits of an operation that declares nothing else.
pub(crate) fn check_traits(cx: &Context, op: OpRef<'_>, traits: &[Trait]) -> Checked {
    let wrong_shape = traits.iter().find_map(|&what| structural(cx, op, what));
    let wrong = wrong_shape.or_else(|| traits.iter().find_map(|&what| native(cx, op, what)));
    wrong.map_or(Ok(()), |message| Err(op.op_error(cx, &message)))
}

/// What is wrong by a trait that is about the structure.
fn structural(cx: &Context, op: OpRef<'_>, what: Trait) -> Option<String> {
    match what {
        Trait::OperandSegments => {
            segments(cx, op, "operandSegmentSizes", "operand", op.operands().len())
        }
        Trait::ResultSegments => {
            segments(cx, op, "resultSegmentSizes", "result", op.results().len())
        }
        Trait::NoRegionArguments => region_arguments(op),
        Trait::SingleBlock => single_blocks(cx, op),
        _ => None,
    }
}

/// What is wrong by a trait that isn't about the structure.
fn native(cx: &Context, op: OpRef<'_>, what: Trait) -> Option<String> {
    let operands: Vec<_> = op.operand_types().collect();
    let results: Vec<_> = op.result_types().collect();
    let all = [&operands[..], &results[..]].concat();
    let differ = |types: &[Type]| types.windows(2).any(|pair| pair[0] != pair[1]);
    let elements_differ =
        |types: &[Type]| differ(&types.iter().map(|&ty| cx.scalar_type(ty)).collect::<Vec<_>>());
    if let Some(message) = too_few(what, operands.len(), results.len()) {
        return Some(message);
    }
    let (is_wrong, message) = match what {
        Trait::Terminator => {
            let block = op.body.block_of(op.id);
            let is_last = block.is_some_and(|block| op.body.last_op(block) == Some(op.id));
            (!is_last, "must be the last operation in the parent block")
        }
        Trait::SameTypeOperands => {
            (differ(&operands), "requires all operands to have the same type")
        }
        Trait::SameOperandsShape => {
            (!shapes_fit(cx, &operands), "requires the same shape for all operands")
        }
        Trait::SameOperandsAndResultShape => {
            (!shapes_fit(cx, &all), "requires the same shape for all operands and results")
        }
        Trait::SameOperandsElementType => {
            (elements_differ(&operands), "requires the same element type for all operands")
        }
        Trait::SameOperandsAndResultElementType => {
            (elements_differ(&all), "requires the same element type for all operands and results")
        }
        Trait::SameOperandsAndResultType => return same_types(cx, &operands, &results),
        Trait::SameOperandsAndResultRank => return ranks(cx, &operands, &results),
        Trait::Elementwise => return elementwise(cx, &operands, &results),
        _ => return None,
    };
    is_wrong.then(|| message.to_owned())
}

/// Whether there is nothing to compare. An operation that says how many operands and results it has
/// was checked for that before.
fn too_few(what: Trait, operands: usize, results: usize) -> Option<String> {
    let (needs_operand, needs_result) = match what {
        Trait::SameOperandsShape
        | Trait::SameOperandsElementType
        | Trait::SameOperandsAndResultRank => (true, false),
        Trait::SameOperandsAndResultShape
        | Trait::SameOperandsAndResultElementType
        | Trait::SameOperandsAndResultType => (true, true),
        _ => (false, false),
    };
    if needs_operand && operands == 0 {
        return Some("expected 1 or more operands, but found 0".to_owned());
    }
    (needs_result && results == 0).then(|| "expected 1 or more results".to_owned())
}

fn same_types(cx: &Context, operands: &[Type], results: &[Type]) -> Option<String> {
    let &first = results.first()?;
    let encoding = |ty| match cx.type_data(ty) {
        TypeData::Tensor { encoding, .. } => *encoding,
        _ => None,
    };
    for &ty in results[1..].iter().chain(operands) {
        if cx.scalar_type(ty) != cx.scalar_type(first) || !shape_fits(cx, ty, first) {
            return Some("requires the same type for all operands and results".to_owned());
        }
        if encoding(first).is_some() && encoding(first) != encoding(ty) {
            return Some("requires the same encoding for all operands and results".to_owned());
        }
    }
    None
}

fn ranks(cx: &Context, operands: &[Type], results: &[Type]) -> Option<String> {
    let rank = |&ty: &Type| cx.shape(ty).map(<[i64]>::len);
    let first = operands.iter().chain(results).find_map(rank)?;
    let differs = |types: &[Type]| types.iter().filter_map(rank).any(|rank| rank != first);
    if differs(operands) {
        return Some("operands don't have matching ranks".to_owned());
    }
    differs(results).then(|| "result type has different rank than operands".to_owned())
}

fn elementwise(cx: &Context, operands: &[Type], results: &[Type]) -> Option<String> {
    let kind = |ty: Type| match cx.type_data(ty) {
        TypeData::Vector { .. } => Some(0),
        TypeData::Tensor { .. } => Some(1),
        TypeData::UnrankedTensor { .. } => Some(2),
        _ => None,
    };
    let mapped = |types: &[Type]| -> Vec<Type> {
        types.iter().copied().filter(|&ty| kind(ty).is_some()).collect()
    };
    let (from, to) = (mapped(operands), mapped(results));
    let message = match (from.is_empty(), to.is_empty()) {
        (true, true) => return None,
        (true, false) => "if a result is non-scalar, then at least one operand must be non-scalar",
        (false, true) => {
            "if an operand is non-scalar, then there must be at least one non-scalar result"
        }
        _ if to.len() != results.len() => {
            "if an operand is non-scalar, then all results must be non-scalar"
        }
        _ => {
            let all = [from, to].concat();
            if all.iter().all(|&ty| kind(ty) == kind(all[0])) && shapes_fit(cx, &all) {
                return None;
            }
            "all non-scalar operands/results must have the same shape and base type"
        }
    };
    Some(message.to_owned())
}
