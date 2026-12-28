//! Finds an operation's parts by the names that its declaration gives them.

use std::ops::Range;

use super::{Count, Derived, Rule, Shape, Slot};
use crate::body::OpRef;
use crate::context::Context;
use crate::data::{Type, TypeData};
use crate::dialect::Trait;
use crate::interfaces::SetName;

/// The values that each name stands for, as ranges of all the operands or results.
pub type Groups = Vec<Range<usize>>;

impl Shape {
    /// Whether a trait is among the rules.
    #[must_use]
    pub fn has(&self, what: Trait) -> bool {
        self.rules.contains(&Rule::Trait(what))
    }
    /// Whether an interface with this name in MLIR is among those that the operation answers.
    #[must_use]
    pub fn has_interface(&self, name: &str) -> bool {
        self.interfaces.iter().any(|interface| interface == name)
    }
    /// The attributes that tell how many operands or results each name stands for, and how many
    /// names there are.
    pub(crate) fn segments(&self) -> impl Iterator<Item = (&'static str, usize)> {
        let operands = (Trait::OperandSegments, "operandSegmentSizes", self.operands.len());
        let results = (Trait::ResultSegments, "resultSegmentSizes", self.results.len());
        let given = [operands, results].into_iter().filter(|(what, ..)| self.has(*what));
        given.map(|(_, name, count)| (name, count))
    }
    /// The operands that each name stands for. Nothing if they don't fit the declaration.
    #[must_use]
    pub fn operand_groups(&self, cx: &Context, op: OpRef<'_>) -> Option<Groups> {
        let sizes = if self.has(Trait::OperandSegments) {
            Some(cx.as_ints(op.attr(cx, "operandSegmentSizes")?)?)
        } else {
            None
        };
        groups(&self.operands, op.operands().len(), sizes)
    }
    /// The results that each name stands for. Nothing if they don't fit the declaration.
    #[must_use]
    pub fn result_groups(&self, cx: &Context, op: OpRef<'_>) -> Option<Groups> {
        let sizes = if self.has(Trait::ResultSegments) {
            Some(cx.as_ints(op.attr(cx, "resultSegmentSizes")?)?)
        } else {
            None
        };
        groups(&self.results, op.results().len(), sizes)
    }
    /// Gives several results the names that the declaration has for them. A name that stands for
    /// many is that of the first.
    pub(crate) fn name_results(&self, cx: &Context, op: OpRef<'_>, set: SetName<'_>) {
        let has_names = self.results.iter().any(|slot| !slot.name.is_empty());
        if self.results.len() < 2 || !has_names || self.has_interface("OpAsmOpInterface") {
            return;
        }
        let groups = self.result_groups(cx, op).unwrap_or_default();
        for (slot, group) in self.results.iter().zip(groups).filter(|(_, group)| !group.is_empty())
        {
            set(op.body.result(op.id, group.start), &slot.name);
        }
    }
    /// The types of what a name stands for: operands, results, or the value of an attribute.
    #[must_use]
    pub fn types_of(&self, cx: &Context, op: OpRef<'_>, name: &str) -> Option<Vec<Type>> {
        if let Some(at) = self.operands.iter().position(|slot| slot.name == name) {
            let group = self.operand_groups(cx, op)?.swap_remove(at);
            return Some(op.operand_types().skip(group.start).take(group.len()).collect());
        }
        if let Some(at) = self.results.iter().position(|slot| slot.name == name) {
            let group = self.result_groups(cx, op)?.swap_remove(at);
            return Some(op.result_types().skip(group.start).take(group.len()).collect());
        }
        let attr = op.attr(cx, name)?;
        Some(vec![cx.attr_type(attr)?])
    }
}

/// Splits `total` values among the slots.
fn groups(slots: &[Slot], total: usize, sizes: Option<Vec<i64>>) -> Option<Groups> {
    let sizes: Vec<usize> = match sizes {
        Some(sizes) => sizes.into_iter().map(usize::try_from).collect::<Result<_, _>>().ok()?,
        None => {
            // All that stand for many stand for the same number.
            let fixed = slots.iter().filter(|slot| slot.count == Count::One).count();
            let open = slots.len() - fixed;
            let rest = total.checked_sub(fixed)?;
            let each = rest.checked_div(open).unwrap_or(0);
            if each * open != rest {
                return None;
            }
            slots.iter().map(|slot| if slot.count == Count::One { 1 } else { each }).collect()
        }
    };
    if sizes.len() != slots.len() {
        return None;
    }
    let mut start = 0_usize;
    let mut next = |size| {
        let group = start..start.checked_add(size)?;
        start = group.end;
        Some(group)
    };
    let groups = sizes.into_iter().map(&mut next).collect::<Option<_>>()?;
    (start == total).then_some(groups)
}

impl Derived {
    /// The types that follow from the types of something else.
    #[must_use]
    pub fn of(self, cx: &Context, from: &[Type]) -> Option<Vec<Type>> {
        let &first = from.first()?;
        Some(match self {
            Self::Same => from.to_vec(),
            Self::Element => vec![cx.element_type(first)?],
            Self::BoolLike => vec![cx.with_element(first, Type::I1)],
            Self::Inputs | Self::Results => {
                let TypeData::Function { inputs, results } = cx.type_data(first) else {
                    return None;
                };
                if self == Self::Inputs { inputs.to_vec() } else { results.to_vec() }
            }
        })
    }
}
