//! Changing operations one at a time, so that others hear of each change.
//!
//! A [`Pattern`] looks at one operation and may replace it. It changes the body through a
//! [`Rewriter`], which tells a [`Listener`] what happens. So whoever applies patterns knows which
//! operations to look at again. A [`Fold`] is simpler: it computes what an operation gives.
//!
//! The order of the changes and what is told about them follow `mlir/lib/IR/PatternMatch.cpp`, and
//! folding follows `OpDefinition.h` and `Operation.cpp`, of LLVM 23.1.4.

use std::sync::Arc;

use smallvec::{SmallVec, smallvec};

use crate::body::{BlockId, Body, Mapping, OpId, OpRef, OpState, Place, RegionId, ValueId};
use crate::context::Context;
use crate::data::{Attr, Type};
use crate::dialect::Trait;
use crate::location::Loc;

/// Hears of the changes that a [`Rewriter`] makes.
pub trait Listener {
    /// An operation is new, or was moved to where it is.
    fn inserted(&mut self, _cx: &Context, _body: &Body, _op: OpId) {}
    /// Something about an operation itself is different.
    fn modified(&mut self, _cx: &Context, _body: &Body, _op: OpId) {}
    /// These values will be used where the results of an operation were.
    fn replaced(&mut self, _cx: &Context, _body: &Body, _op: OpId, _with: &[ValueId]) {}
    /// An operation will go. All inside it has gone already.
    fn erased(&mut self, _cx: &Context, _body: &Body, _op: OpId) {}
}

/// Nobody hears of the changes.
pub struct Silent;

impl Listener for Silent {}

/// Changes a body, and tells a [`Listener`] about it.
pub struct Rewriter<'a> {
    /// Where types and attributes are kept.
    pub cx: &'a Context,
    /// The body to change. What is changed here directly is told with [`Rewriter::modify`].
    pub body: &'a mut Body,
    listener: &'a mut dyn Listener,
    /// Where new operations go: before an operation or at the end of a block.
    at: Place,
}

impl<'a> Rewriter<'a> {
    /// Changes a body, and puts new operations at a place.
    pub fn new(
        cx: &'a Context,
        body: &'a mut Body,
        listener: &'a mut dyn Listener,
        at: Place,
    ) -> Self {
        let mut rewriter = Self { cx, body, listener, at };
        rewriter.set_place(at);
        rewriter
    }
    /// An operation, to read it.
    #[must_use]
    pub fn op(&self, op: OpId) -> OpRef<'_> {
        self.body.op(op)
    }
    /// Where the next new operation goes.
    #[must_use]
    pub fn place(&self) -> Place {
        self.at
    }
    /// Says where new operations go. Each goes after the one that was made before it.
    pub fn set_place(&mut self, at: Place) {
        let before = |next: Option<OpId>, block| next.map_or(Place::End(block), Place::Before);
        self.at = match at {
            Place::Start(block) => before(self.body.first_op(block), block),
            Place::After(op) => {
                let block = self.body.block_of(op).expect("an operation in a block");
                before(self.body.next(op), block)
            }
            at => at,
        };
    }

    // ---- Making and changing operations ---------------------------------------------------------

    /// Makes an operation.
    pub fn insert(&mut self, state: OpState) -> OpId {
        let op = self.body.insert(state, self.at);
        self.listener.inserted(self.cx, self.body, op);
        op
    }
    /// Makes a constant in the way of the dialect of an operation. `None` if it can't.
    pub fn constant(&mut self, like: OpId, value: Attr, ty: Type, loc: Loc) -> Option<OpId> {
        let dialect = self.cx.op_dialect(self.body.name(like))?;
        dialect.materialize.as_ref()?(self, value, ty, loc)
    }
    /// Copies an operation with all inside it. Operands without an entry in the mapping stay the
    /// same.
    pub fn copy(&mut self, op: OpId, map: &mut Mapping) -> OpId {
        let copy = self.body.copy_op(None, op, map);
        self.body.put(copy, self.at);
        self.tell_inserted(copy);
        copy
    }
    fn tell_inserted(&mut self, op: OpId) {
        self.listener.inserted(self.cx, self.body, op);
        for region in SmallVec::<[RegionId; 2]>::from_slice(self.body.regions(op)) {
            for inner in self.body.ops_inside(region) {
                self.listener.inserted(self.cx, self.body, inner);
            }
        }
    }
    /// Changes an operation itself: its operands, attributes or anything else but its place.
    pub fn modify<T>(&mut self, op: OpId, change: impl FnOnce(&mut Body) -> T) -> T {
        let given = change(self.body);
        self.listener.modified(self.cx, self.body, op);
        given
    }
    /// Uses values where the results of an operation were, and erases it.
    pub fn replace(&mut self, op: OpId, with: &[ValueId]) {
        self.replace_results(op, with);
        self.erase(op);
    }
    /// Uses values where the results of an operation were. The operation stays.
    pub fn replace_results(&mut self, op: OpId, with: &[ValueId]) {
        assert_eq!(self.body.result_count(op), with.len(), "a value for each result");
        self.listener.replaced(self.cx, self.body, op, with);
        for (old, &new) in self.body.results(op).zip(with) {
            self.replace_uses(old, new);
        }
    }
    /// Makes an operation, and uses its results where those of an old one were, which is erased.
    pub fn replace_with(&mut self, op: OpId, state: OpState) -> OpId {
        let new = self.insert(state);
        let results: SmallVec<[ValueId; 2]> = self.body.results(new).collect();
        self.replace(op, &results);
        new
    }
    /// Makes an operation again without the results that the test names, which nothing may use. Its
    /// regions move to the new one, and the old one is erased.
    pub fn remake_without(&mut self, op: OpId, is_gone: impl Fn(ValueId) -> bool) -> OpId {
        let old: SmallVec<[ValueId; 4]> = self.body.results(op).collect();
        let mut state = self.body.state_of(op, &Mapping::default());
        let stay = old.iter().filter(|&&result| !is_gone(result));
        state.results = stay.map(|&result| self.body.type_of(result)).collect();
        state.regions = SmallVec::from_slice(self.body.regions(op));
        state.regions.iter().for_each(|&region| self.body.detach_region(region));
        let at = std::mem::replace(&mut self.at, Place::Before(op));
        let new = self.insert(state);
        self.at = at;
        let mut results = self.body.results(new);
        let mut with = |result| if is_gone(result) { Some(result) } else { results.next() };
        let with: SmallVec<[ValueId; 4]> = old.iter().filter_map(|&old| with(old)).collect();
        self.replace(op, &with);
        new
    }
    /// Uses a value wherever another one was used.
    pub fn replace_uses(&mut self, old: ValueId, new: ValueId) {
        self.replace_uses_if(old, new, |_, _| true);
    }
    /// Uses a value for another one in the operations that the test accepts.
    pub fn replace_uses_if(
        &mut self,
        old: ValueId,
        new: ValueId,
        accept: impl Fn(&Body, OpId) -> bool,
    ) {
        if old == new {
            return;
        }
        for (user, index) in self.body.uses(old).collect::<SmallVec<[_; 4]>>() {
            if accept(self.body, user) {
                self.modify(user, |body| body.set_operand(user, index, new));
            }
        }
    }
    /// Moves an operation.
    pub fn move_op(&mut self, op: OpId, to: Place) {
        self.body.move_op(op, to);
        self.listener.inserted(self.cx, self.body, op);
    }

    // ---- Erasing --------------------------------------------------------------------------------

    /// Erases an operation and all inside it. Nothing may use its results.
    pub fn erase(&mut self, op: OpId) {
        if self.at == Place::Before(op) {
            self.set_place(Place::After(op));
        }
        self.erase_tree(op);
    }
    /// Erases what uses a value before what makes it, as far as that is possible.
    fn erase_tree(&mut self, op: OpId) {
        for region in SmallVec::<[RegionId; 2]>::from_slice(self.body.regions(op)).into_iter().rev()
        {
            // Some blocks may not be reached from the first.
            while let Some(entry) = self.body.entry(region) {
                let blocks = self.body.post_order(entry);
                blocks.iter().for_each(|&block| self.erase_ops_in(block));
                self.body.erase_blocks(&blocks);
            }
        }
        self.listener.erased(self.cx, self.body, op);
        self.forget_results(op);
        self.body.erase(op);
    }
    fn erase_ops_in(&mut self, block: BlockId) {
        while let Some(last) = self.body.last_op(block) {
            self.erase_tree(last);
        }
        for arg in self.body.args(block).to_vec() {
            self.forget_uses(arg);
        }
    }
    /// Has nothing use the results of an operation any more. In a graph region an operation can use
    /// what a later one makes, and both go.
    pub fn forget_results(&mut self, op: OpId) {
        self.body.results(op).for_each(|value| self.forget_uses(value));
    }
    fn forget_uses(&mut self, value: ValueId) {
        let users: SmallVec<[OpId; 4]> = self.body.uses(value).map(|(user, _)| user).collect();
        for user in users {
            let others = self.body.operands(user).filter(|&operand| operand != value);
            let others: SmallVec<[ValueId; 4]> = others.collect();
            self.body.set_operands(user, &others);
        }
    }
    /// Erases a block and all in it, which nothing may use.
    pub fn erase_block(&mut self, block: BlockId) {
        self.erase_ops_in(block);
        self.body.erase_block(block);
    }

    // ---- Blocks ---------------------------------------------------------------------------------

    /// Makes a block with arguments of these types, before another block or at the end of a region.
    /// New operations then go into it.
    pub fn new_block(
        &mut self,
        region: RegionId,
        before: Option<BlockId>,
        args: &[(Type, Loc)],
    ) -> BlockId {
        let block = self.body.new_block();
        self.body.put_block(block, region, before);
        for &(ty, loc) in args {
            self.body.add_arg(block, ty, loc);
        }
        self.at = Place::End(block);
        block
    }
    /// Moves the operations of a block to a place in another one, and erases the block. The values
    /// stand for its arguments.
    pub fn inline_block(&mut self, block: BlockId, to: Place, values: &[ValueId]) {
        assert_eq!(self.body.args(block).len(), values.len(), "a value for each argument");
        for (arg, &value) in self.body.args(block).to_vec().into_iter().zip(values) {
            self.replace_uses(arg, value);
        }
        let old = std::mem::replace(&mut self.at, to);
        self.set_place(to);
        let to = self.at;
        while let Some(op) = self.body.first_op(block) {
            self.move_op(op, to);
        }
        self.at = if old == Place::End(block) { to } else { old };
        self.body.erase_block(block);
    }
    /// Moves an operation and all after it to a new block behind the old one.
    pub fn split_block(&mut self, first: OpId) -> BlockId {
        let block = self.body.block_of(first).expect("an operation in a block");
        let region = self.body.region_of(block).expect("a block in a region");
        let new = self.body.new_block();
        self.body.put_block(new, region, self.body.next_block(block));
        while self.body.block_of(first) != Some(new) {
            let last = self.body.last_op(block).expect("the first one to move is still there");
            self.move_op(last, Place::Start(new));
        }
        new
    }
}

/// Changes one operation if it has a certain form. `None` means that it hasn't, and then nothing may
/// have changed.
pub type Apply = Arc<dyn Fn(&mut Rewriter<'_>, OpId) -> Option<()> + Send + Sync>;

/// A way to improve or lower operations.
#[derive(Clone)]
pub struct Pattern {
    /// A name, for options and messages.
    pub name: String,
    /// The name of the operations that it looks at, or all.
    pub root: Option<String>,
    /// Of several that fit, the one with the greatest benefit is tried first.
    pub benefit: u16,
    /// The change.
    pub apply: Apply,
}

impl Pattern {
    /// A pattern for the operations with a name.
    pub fn new(
        name: &str,
        root: &str,
        apply: impl Fn(&mut Rewriter<'_>, OpId) -> Option<()> + Send + Sync + 'static,
    ) -> Self {
        let root = Some(root.to_owned());
        Self { name: name.to_owned(), root, benefit: 1, apply: Arc::new(apply) }
    }
    /// A pattern that looks at every operation.
    pub fn any(
        name: &str,
        apply: impl Fn(&mut Rewriter<'_>, OpId) -> Option<()> + Send + Sync + 'static,
    ) -> Self {
        Self { name: name.to_owned(), root: None, benefit: 1, apply: Arc::new(apply) }
    }
    /// Sets the benefit.
    #[must_use]
    pub fn with_benefit(mut self, benefit: u16) -> Self {
        self.benefit = benefit;
        self
    }
}

/// Makes a constant operation that gives a value of a type.
pub type Materialize =
    Arc<dyn Fn(&mut Rewriter<'_>, Attr, Type, Loc) -> Option<OpId> + Send + Sync>;

/// What a result of an operation always is.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Folded {
    /// This value, which is there already.
    Value(ValueId),
    /// This constant.
    Attr(Attr),
}

/// What came of folding.
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum Outcome {
    /// The operation is a simpler one now.
    Changed,
    /// It isn't needed, because each result is one of these.
    Known(SmallVec<[Folded; 1]>),
}

impl From<ValueId> for Outcome {
    fn from(value: ValueId) -> Self {
        Self::Known(smallvec![Folded::Value(value)])
    }
}

impl From<Attr> for Outcome {
    fn from(value: Attr) -> Self {
        Self::Known(smallvec![Folded::Attr(value)])
    }
}

/// An operation that is being folded.
pub struct Folding<'a> {
    /// Where types and attributes are kept.
    pub cx: &'a Context,
    /// The body with the operation. A fold may change the operation, but nothing else.
    pub body: &'a mut Body,
    /// The operation.
    pub op: OpId,
    /// What each operand always is, if a constant makes it.
    pub constants: &'a [Option<Attr>],
}

impl Folding<'_> {
    /// The operation, to read it.
    #[must_use]
    pub fn this(&self) -> OpRef<'_> {
        OpRef { body: self.body, id: self.op }
    }
    /// An operand.
    ///
    /// # Panics
    /// If there are fewer.
    #[must_use]
    pub fn operand(&self, at: usize) -> ValueId {
        self.body.operand(self.op, at)
    }
    /// What an operand always is, if that is known.
    #[must_use]
    pub fn constant(&self, at: usize) -> Option<Attr> {
        self.constants.get(at).copied().flatten()
    }
    /// The type of the first result.
    ///
    /// # Panics
    /// If there is none.
    #[must_use]
    pub fn result_type(&self) -> Type {
        self.body.type_of(self.body.result(self.op, 0))
    }
}

/// Finds out what an operation gives, or makes it simpler. `None` if it can't.
pub type Fold = Arc<dyn Fn(&mut Folding<'_>) -> Option<Outcome> + Send + Sync>;

/// Folds an operation with what is known about its operands.
pub fn fold(cx: &Context, body: &mut Body, op: OpId) -> Option<Outcome> {
    let constants = body.operands(op).map(|value| body.constant(cx, value));
    let constants = constants.collect::<SmallVec<[_; 4]>>();
    fold_with(&mut Folding { cx, body, op, constants: &constants })
}

/// Folds an operation, with what each of its operands always is.
pub fn fold_with(this: &mut Folding<'_>) -> Option<Outcome> {
    let cx = this.cx;
    let name = this.body.name(this.op);
    // A body of its own has neither operands nor results.
    if this.body.child(this.op).is_some() {
        return None;
    }
    let own = cx.op_def(name).and_then(|def| def.fold.as_ref()).and_then(|fold| fold(this));
    let own = own.map(|outcome| changed_if_same(this, outcome));
    if own.is_none() || own == Some(Outcome::Changed) {
        let by_trait = cx.op_def(name).and_then(|def| {
            let is_cast = def.interfaces.cast.is_some();
            fold_traits(this, &def.traits).or_else(|| cast_to_itself(this).filter(|_| is_cast))
        });
        if by_trait.is_some() {
            return by_trait;
        }
    }
    own.or_else(|| cx.op_dialect(name)?.fold.as_ref()?(this))
}

/// An operation whose result is its own result was changed.
fn changed_if_same(this: &Folding<'_>, outcome: Outcome) -> Outcome {
    match &outcome {
        Outcome::Known(known) => match known[..] {
            [Folded::Value(value)] if value == this.body.result(this.op, 0) => Outcome::Changed,
            _ => outcome,
        },
        Outcome::Changed => outcome,
    }
}

fn fold_traits(this: &mut Folding<'_>, traits: &[Trait]) -> Option<Outcome> {
    traits.iter().find_map(|what| match what {
        Trait::Commutative => constants_last(this),
        Trait::Idempotent => twice_is_once(this),
        Trait::Involution => twice_is_nothing(this),
        _ => None,
    })
}

/// Moves the constant operands of an operation behind the others.
fn constants_last(this: &mut Folding<'_>) -> Option<Outcome> {
    let is_known = |at: &usize| this.constant(*at).is_some();
    let (known, others): (Vec<_>, Vec<_>) =
        (0..this.body.operand_count(this.op)).partition(is_known);
    let order = [others, known].concat();
    if order.is_sorted() {
        return None;
    }
    let operands: Vec<_> = order.into_iter().map(|at| this.operand(at)).collect();
    this.body.set_operands(this.op, &operands);
    Some(Outcome::Changed)
}

/// `f(f(x))` is `f(x)`, and `g(x, x)` is `x`.
fn twice_is_once(this: &mut Folding<'_>) -> Option<Outcome> {
    let first = this.operand(0);
    let is_same = match this.body.operand_count(this.op) {
        1 => made_by_same(this, first).is_some(),
        _ => first == this.operand(1),
    };
    is_same.then(|| first.into())
}

/// `f(f(x))` is `x`.
fn twice_is_nothing(this: &mut Folding<'_>) -> Option<Outcome> {
    let inner = made_by_same(this, this.operand(0))?;
    Some(changed_if_same(this, this.body.operand(inner, 0).into()))
}

/// A cast to the types that the operands have already does nothing.
fn cast_to_itself(this: &Folding<'_>) -> Option<Outcome> {
    let operands: Vec<_> = this.body.operands(this.op).collect();
    let results: Vec<_> = this.body.results(this.op).collect();
    let types = |values: &[ValueId]| -> Vec<_> {
        values.iter().map(|&value| this.body.type_of(value)).collect()
    };
    let does_nothing = !operands.is_empty() && types(&operands) == types(&results);
    does_nothing.then(|| Outcome::Known(operands.into_iter().map(Folded::Value).collect()))
}

fn made_by_same(this: &Folding<'_>, value: ValueId) -> Option<OpId> {
    this.body.maker(value).filter(|&maker| this.body.name(maker) == this.body.name(this.op))
}
