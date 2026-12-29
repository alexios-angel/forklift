//! What operations do to memory, and whether they can be left out or done early.
//!
//! The rules follow `mlir/lib/Interfaces/SideEffectInterfaces.cpp` of LLVM 23.1.4. An operation that
//! says nothing about itself may do anything.

use crate::body::{Body, OpId, OpRef, ValueId};
use crate::context::Context;
use crate::data::Attr;
use crate::declare::{Effect, Shape};
use crate::dialect::Trait;
use crate::symbol::is_symbol;

/// A kind of memory, or of something else that keeps what is written to it.
#[derive(PartialEq, Eq, Debug)]
pub struct Resource {
    /// What messages call it.
    pub name: &'static str,
    /// The kind that it is a part of.
    pub parent: Option<&'static Resource>,
    /// Whether a pointer can lead to it.
    pub is_addressable: bool,
}

/// Memory in general.
pub static MEMORY: Resource = Resource { name: "<Default>", parent: None, is_addressable: true };

impl Resource {
    fn is_part_of(&self, other: &Resource) -> bool {
        self == other || self.parent.is_some_and(|parent| parent.is_part_of(other))
    }
    /// Whether nothing belongs to both.
    #[must_use]
    pub fn is_apart_from(&self, other: &Resource) -> bool {
        !self.is_part_of(other) && !other.is_part_of(self)
    }
}

/// Something that an operation does to memory.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Touch {
    /// What it does.
    pub effect: Effect,
    /// The operand, result or argument that stands for the memory. Without one it can be any
    /// memory of its kind.
    pub value: Option<ValueId>,
    /// The symbol whose memory it is.
    pub symbol: Option<Attr>,
    /// The kind of memory.
    pub resource: &'static Resource,
}

impl Touch {
    /// Something done to memory that isn't known better.
    #[must_use]
    pub fn new(effect: Effect) -> Self {
        Self { effect, value: None, symbol: None, resource: &MEMORY }
    }
    /// Something done to the memory that a value stands for.
    #[must_use]
    pub fn on(effect: Effect, value: ValueId) -> Self {
        Self { value: Some(value), ..Self::new(effect) }
    }
    /// Whether both can be about the same memory.
    #[must_use]
    pub fn may_meet(&self, other: &Touch) -> bool {
        // A value is a pointer, which leads to nothing that isn't addressable.
        let is_missed = |a: &Touch, b: &Touch| a.value.is_some() && !b.resource.is_addressable;
        let is_apart = self.resource.is_apart_from(other.resource);
        !is_apart && !is_missed(self, other) && !is_missed(other, self)
    }
}

/// Whether an operation can be done where it wouldn't have been done before.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Early {
    /// Always.
    Yes,
    /// It could stop the program, or loop forever.
    No,
    /// If all operations inside it can.
    IfInside,
}

impl<'a> OpRef<'a> {
    /// What it does to memory itself, without what is inside it. `None` if it doesn't say.
    #[must_use]
    pub fn touches(self, cx: &Context) -> Option<Vec<Touch>> {
        let def = self.def(cx)?;
        if let Some(effects) = def.interfaces.effects {
            return Some(effects(cx, self));
        }
        if def.has(Trait::Pure) || def.has(Trait::NoMemoryEffect) {
            return Some(Vec::new());
        }
        let shape = def.shape.as_deref().filter(|shape| !shape.effects.is_empty())?;
        Some(declared(cx, self, shape))
    }
    /// What it and all inside it do to memory. `None` if one of them doesn't say.
    #[must_use]
    pub fn touches_deep(self, cx: &Context) -> Option<Vec<Touch>> {
        let is_deep = self.does_what_is_inside(cx);
        let mut all = self.touches(cx).or_else(|| is_deep.then(Vec::new))?;
        if is_deep {
            for inner in self.directly_inside() {
                all.extend(inner.touches_deep(cx)?);
            }
        }
        Some(all)
    }
    fn does_what_is_inside(self, cx: &Context) -> bool {
        self.def(cx).is_some_and(|def| def.has(Trait::RecursiveMemoryEffects))
    }
    /// The operations in the blocks of its regions, without what is inside those.
    pub fn directly_inside(self) -> impl Iterator<Item = OpRef<'a>> {
        let blocks = self.regions().iter().flat_map(move |&region| self.body.region_blocks(region));
        blocks.flat_map(move |block| self.body.block_ops(block)).map(move |op| self.body.op(op))
    }
    /// Whether operations are nested in it more than this many levels deep. Printing and checking
    /// need some stack for each level.
    #[must_use]
    pub fn is_deeper_than(self, levels: u32) -> bool {
        let mut level = vec![self];
        for _ in 0..=levels {
            level = level.into_iter().flat_map(OpRef::directly_inside).collect();
        }
        !level.is_empty()
    }
    /// Whether it and all inside it leave memory alone.
    #[must_use]
    pub fn leaves_memory_alone(self, cx: &Context) -> bool {
        self.touches_deep(cx).is_some_and(|all| all.is_empty())
    }
    /// Whether it could go if nothing used its results: all that it does is to read, or to make
    /// memory that is its own result.
    #[must_use]
    pub fn is_removable(self, cx: &Context) -> bool {
        // Without a declaration it may be the end of its block.
        let kept = |def: &crate::dialect::OpDef| def.has(Trait::Terminator) || is_symbol(cx, self);
        !self.def(cx).is_none_or(kept) && self.only_reads(cx)
    }
    fn only_reads(self, cx: &Context) -> bool {
        let is_deep = self.does_what_is_inside(cx);
        let Some(touches) = self.touches(cx).or_else(|| is_deep.then(Vec::new)) else {
            return false;
        };
        let makes = |value| {
            let is_that =
                |touch: &Touch| touch.effect == Effect::Allocate && touch.value == Some(value);
            touches.iter().any(is_that)
        };
        let own = |value| self.results().any(|result| result == value) && makes(value);
        let harmless = |touch: &Touch| touch.effect == Effect::Read || touch.value.is_some_and(own);
        touches.iter().all(harmless)
            && (!is_deep || self.directly_inside().all(|inner| inner.only_reads(cx)))
    }
    /// Whether it can be done where it wouldn't have been done before.
    #[must_use]
    pub fn can_be_early(self, cx: &Context) -> bool {
        let Some(def) = self.def(cx) else { return false };
        let early = match def.interfaces.early {
            Some(early) => early(cx, self),
            None if def.has(Trait::Pure) => Early::Yes,
            None if def.has(Trait::RecursivelySpeculatable) => Early::IfInside,
            None => Early::No,
        };
        match early {
            Early::Yes => true,
            Early::No => false,
            Early::IfInside => self.directly_inside().all(|inner| inner.can_be_early(cx)),
        }
    }
}

/// The effects that a declaration lists, with the values that its names stand for.
fn declared(cx: &Context, op: OpRef<'_>, shape: &Shape) -> Vec<Touch> {
    let mut found = Vec::new();
    for (effect, name) in &shape.effects {
        // An attribute names a symbol, whose memory isn't that of a value.
        let Some(name) = name else {
            found.push(Touch::new(*effect));
            continue;
        };
        if shape.attrs.iter().any(|slot| slot.name == *name) {
            let symbol = op.attr(cx, name);
            found.extend(symbol.map(|_| Touch { symbol, ..Touch::new(*effect) }));
        }
        let operands = op.operands_in(op.operand_range(cx, name));
        let values = operands.chain(op.results_in(op.result_range(cx, name)));
        found.extend(values.map(|value| Touch::on(*effect, value)));
    }
    found
}

impl Body {
    /// Whether nothing would change if an operation went.
    #[must_use]
    pub fn is_dead(&self, cx: &Context, op: OpId) -> bool {
        self.all_unused(op) && self.op(op).is_removable(cx)
    }
}
