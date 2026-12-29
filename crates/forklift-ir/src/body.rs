//! The arena that holds a function's operations, and the ways to change them.
//!
//! Each operation that sees nothing from around it, takes no operands and gives no results has a body
//! of its own: a module, a function. It is the first operation of its body. The body around it holds
//! a *stub* in its place. So passes can work on many functions at once without locks.

use std::ops::Range;
use std::sync::Arc;

use rustc_hash::FxHashMap;
use smallvec::SmallVec;

use crate::context::Context;
use crate::data::{Attr, AttrData, OpName, Str, Type};
use crate::dialect::OpDef;
use crate::ids;
use crate::ids::{Id as _, Table};
use crate::location::{Diagnostic, Loc};
use crate::text::show_op;

ids! {
    /// An operation in a body.
    OpId,
    /// A result of an operation or an argument of a block.
    ValueId,
    /// A block of operations.
    BlockId,
    /// A region: a list of blocks that an operation holds.
    RegionId,
    /// One operand of one operation.
    UseId,
    /// The parts that few operations have.
    ExtraId,
}

/// What gives a value.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Source {
    /// A result of an operation.
    Op(OpId),
    /// An argument of a block.
    Block(BlockId),
}

#[derive(Clone, Debug)]
struct OpRow {
    /// `None` in the place of an operation that was erased.
    name: Option<OpName>,
    properties: Option<Attr>,
    attrs: Option<Attr>,
    loc: Loc,
    block: Option<BlockId>,
    previous: Option<OpId>,
    next: Option<OpId>,
    operands: u32,
    operand_count: u32,
    results: u32,
    result_count: u32,
    extra: Option<ExtraId>,
    /// Grows along the block, if the block says that it is in order.
    order: u32,
}

#[derive(Clone, Default, Debug)]
struct Extra {
    successors: SmallVec<[BlockId; 2]>,
    regions: SmallVec<[RegionId; 2]>,
    /// In a stub, the body that it stands for. Copies of a body share it until one is changed.
    child: Option<Arc<Body>>,
}

#[derive(Clone, Copy, Debug)]
struct Use {
    /// `None` when the operand was taken away.
    value: Option<ValueId>,
    owner: OpId,
    previous: Option<UseId>,
    next: Option<UseId>,
}

#[derive(Clone, Debug)]
struct ValueRow {
    ty: Type,
    source: Source,
    index: u32,
    first_use: Option<UseId>,
}

#[derive(Clone, Default, Debug)]
struct BlockRow {
    region: Option<RegionId>,
    previous: Option<BlockId>,
    next: Option<BlockId>,
    first: Option<OpId>,
    last: Option<OpId>,
    args: Vec<ValueId>,
    arg_locs: Vec<Loc>,
    in_order: bool,
    erased: bool,
}

#[derive(Clone, Debug)]
struct RegionRow {
    owner: Option<OpId>,
    first: Option<BlockId>,
    last: Option<BlockId>,
}

/// What a new operation is made from.
#[derive(Clone, Debug)]
pub struct OpState {
    /// The name of its kind.
    pub name: OpName,
    /// Where it came from.
    pub loc: Loc,
    /// Its operands.
    pub operands: SmallVec<[ValueId; 4]>,
    /// The types of its results.
    pub results: SmallVec<[Type; 2]>,
    /// The dictionary of the attributes that its declaration names.
    pub properties: Option<Attr>,
    /// The dictionary of all other attributes. `None` and an empty one are the same.
    pub attrs: Option<Attr>,
    /// The blocks that it can jump to.
    pub successors: SmallVec<[BlockId; 2]>,
    /// Regions that were made by [`Body::new_region`] and have no owner yet.
    pub regions: SmallVec<[RegionId; 2]>,
}

impl OpState {
    /// An operation without operands, results and all else.
    #[must_use]
    pub fn new(name: OpName, loc: Loc) -> Self {
        Self {
            name,
            loc,
            operands: SmallVec::new(),
            results: SmallVec::new(),
            properties: None,
            attrs: None,
            successors: SmallVec::new(),
            regions: SmallVec::new(),
        }
    }
    /// Adds operands.
    #[must_use]
    pub fn operands(mut self, operands: &[ValueId]) -> Self {
        self.operands.extend_from_slice(operands);
        self
    }
    /// Adds results.
    #[must_use]
    pub fn results(mut self, results: &[Type]) -> Self {
        self.results.extend_from_slice(results);
        self
    }
    /// Sets the attributes that the declaration names.
    #[must_use]
    pub fn properties(mut self, properties: Attr) -> Self {
        self.properties = Some(properties);
        self
    }
    /// Adds blocks to jump to.
    #[must_use]
    pub fn successors(mut self, successors: &[BlockId]) -> Self {
        self.successors.extend_from_slice(successors);
        self
    }
    /// Adds a region.
    #[must_use]
    pub fn region(self, region: RegionId) -> Self {
        self.regions(&[region])
    }
    /// Adds regions.
    #[must_use]
    pub fn regions(mut self, regions: &[RegionId]) -> Self {
        self.regions.extend_from_slice(regions);
        self
    }
    /// Sets an attribute, which can be one that the declaration names.
    #[must_use]
    pub fn set(mut self, cx: &Context, name: &str, value: Attr) -> Self {
        let name = cx.str(name);
        let to =
            if cx.is_property(self.name, name) { &mut self.properties } else { &mut self.attrs };
        let old = to.map_or(&[][..], |all| cx.entries(all));
        let others = old.iter().filter(|entry| entry.0 != name).copied();
        *to = Some(cx.dict(others.chain([(name, value)]).collect()));
        self
    }
    /// Says how many values each name stands for.
    #[must_use]
    pub fn sizes(self, cx: &Context, name: &str, sizes: &[usize]) -> Self {
        let sizes = sizes.iter().map(|&size| i32::try_from(size).expect("few enough values"));
        self.set(cx, name, cx.i32_array(&sizes.collect::<Vec<_>>()))
    }
    /// Adds the attributes that missing ones stand for.
    #[must_use]
    pub fn with_defaults(mut self, cx: &Context) -> Self {
        let all = |dict: Option<Attr>| dict.map_or(Vec::new(), |all| cx.entries(all).to_vec());
        let (mut properties, mut attrs) = (all(self.properties), all(self.attrs));
        cx.add_defaults(self.name, &mut properties, &mut attrs);
        self.properties = Some(cx.dict(properties)).filter(|&all| all != Attr::EMPTY);
        self.attrs = Some(cx.dict(attrs));
        self
    }
}

/// Where in a block to put something.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Place {
    /// Before an operation.
    Before(OpId),
    /// After an operation.
    After(OpId),
    /// At the start of a block.
    Start(BlockId),
    /// At the end of a block.
    End(BlockId),
}

/// Which new values and blocks stand for which old ones, while something is copied.
#[derive(Clone, Default, Debug)]
pub struct Mapping {
    /// New values for old ones.
    pub values: FxHashMap<ValueId, ValueId>,
    /// New blocks for old ones.
    pub blocks: FxHashMap<BlockId, BlockId>,
}

/// How far the numbers of all that was in one body moved when another body took it in.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Shift {
    ops: usize,
    uses: usize,
    values: usize,
    blocks: usize,
    regions: usize,
    extras: usize,
}

fn later<I: ids::Id>(id: I, by: usize) -> I {
    I::new(id.row() + by)
}

impl Shift {
    /// The new number of an operation.
    #[must_use]
    pub fn op(self, id: OpId) -> OpId {
        later(id, self.ops)
    }
    /// The new number of a value.
    #[must_use]
    pub fn value(self, id: ValueId) -> ValueId {
        later(id, self.values)
    }
    /// The new number of a block.
    #[must_use]
    pub fn block(self, id: BlockId) -> BlockId {
        later(id, self.blocks)
    }
    /// The new number of a region.
    #[must_use]
    pub fn region(self, id: RegionId) -> RegionId {
        later(id, self.regions)
    }
}

/// An arena of operations. Its first one is its *root* and holds all others.
#[derive(Clone, Debug, Default)]
pub struct Body {
    ops: Table<OpId, OpRow>,
    uses: Table<UseId, Use>,
    values: Table<ValueId, ValueRow>,
    blocks: Table<BlockId, BlockRow>,
    regions: Table<RegionId, RegionRow>,
    extras: Table<ExtraId, Extra>,
    /// The names that values and blocks should have in a text, for the few bodies that keep them.
    value_names: FxHashMap<ValueId, Str>,
    block_names: FxHashMap<BlockId, Str>,
}

fn number(count: usize) -> u32 {
    u32::try_from(count).expect("fewer than four thousand million of anything")
}

impl Body {
    /// The operation that holds all others.
    #[must_use]
    pub fn root(&self) -> OpId {
        OpId::new(0)
    }
    /// A body whose root has this name and this many empty regions.
    #[must_use]
    pub fn new(name: OpName, loc: Loc, regions: usize) -> Self {
        let mut body = Self::default();
        let mut state = OpState::new(name, loc);
        state.regions = (0..regions).map(|_| body.new_region()).collect();
        body.create(state);
        body
    }

    /// Gives the root what a new operation would have. Its name stays.
    pub(crate) fn finish_root(&mut self, state: OpState) {
        debug_assert!(state.operands.is_empty() && state.results.is_empty());
        let root = self.root();
        for &region in &state.regions {
            self.regions[region].owner = Some(root);
        }
        let extra = Extra { regions: state.regions, ..Extra::default() };
        self.ops[root].extra = Some(self.extras.push(extra));
        self.ops[root].loc = state.loc;
        self.set_properties(root, state.properties);
        self.set_attrs(root, state.attrs.unwrap_or(Attr::EMPTY));
    }
    /// Changes every location, also in the bodies inside.
    pub(crate) fn update_locs(&mut self, change: &impl Fn(Loc) -> Loc) {
        for op in self.ops.ids() {
            self.ops[op].loc = change(self.ops[op].loc);
            if let Some(child) = self.child_mut(op) {
                child.update_locs(change);
            }
        }
        for block in self.blocks.ids() {
            self.blocks[block].arg_locs.iter_mut().for_each(|loc| *loc = change(*loc));
        }
    }

    // ---- Reading operations ---------------------------------------------------------------------

    fn row(&self, op: OpId) -> &OpRow {
        &self.ops[op]
    }
    fn extra(&self, op: OpId) -> Option<&Extra> {
        self.row(op).extra.map(|extra| &self.extras[extra])
    }
    /// The body's own operation or, for a stub, the root of the body that it stands for.
    #[must_use]
    pub fn op(&self, op: OpId) -> OpRef<'_> {
        match self.child(op) {
            Some(child) => OpRef { body: child, id: child.root() },
            None => OpRef { body: self, id: op },
        }
    }
    /// The body that a stub stands for.
    #[must_use]
    pub fn child(&self, op: OpId) -> Option<&Body> {
        self.extra(op)?.child.as_deref()
    }
    /// The body that a stub stands for, to be read from elsewhere. The stub can't change it before
    /// all that share it have let it go.
    #[must_use]
    pub fn share_child(&self, op: OpId) -> Option<Arc<Body>> {
        self.extra(op)?.child.clone()
    }
    /// The body that a stub stands for, to change it.
    pub fn child_mut(&mut self, op: OpId) -> Option<&mut Body> {
        let extra = self.ops[op].extra?;
        self.extras[extra].child.as_mut().map(Arc::make_mut)
    }
    /// Takes the body out of a stub, so that another thread can work on it. Give it back with
    /// [`Body::put_child`].
    pub fn take_child(&mut self, op: OpId) -> Option<Arc<Body>> {
        let extra = self.ops[op].extra?;
        self.extras[extra].child.take()
    }
    /// Gives a body back to its stub.
    pub fn put_child(&mut self, op: OpId, child: Arc<Body>) {
        let extra = self.ops[op].extra.expect("a stub has a place for its body");
        self.extras[extra].child = Some(child);
    }
    /// The stubs in this body, oldest first.
    pub fn stubs(&self) -> impl Iterator<Item = OpId> + '_ {
        self.ops.ids().filter(|&op| self.is_alive(op) && self.child(op).is_some())
    }
    /// The body with the operation itself, if this one only has a stub for it, and its number there.
    pub fn where_it_is(&mut self, op: OpId) -> (&mut Self, OpId) {
        if self.child(op).is_none() {
            return (self, op);
        }
        let child = self.child_mut(op).expect("it is there");
        let root = child.root();
        (child, root)
    }
    /// Works on an operation, and on each inside it that has a body of its own, in that body.
    pub fn each_body(&mut self, op: OpId, work: &mut dyn FnMut(&mut Self, OpId)) {
        work(self, op);
        for stub in self.stubs().filter(|&stub| self.encloses(op, stub)).collect::<Vec<_>>() {
            if let Some(child) = self.child_mut(stub) {
                child.each_body(child.root(), work);
            }
        }
    }
    /// Whether there is such an operation and it wasn't erased.
    #[must_use]
    pub fn is_alive(&self, op: OpId) -> bool {
        self.ops.get(op).is_some_and(|row| row.name.is_some())
    }
    /// The name of an operation's kind.
    #[must_use]
    pub fn name(&self, op: OpId) -> OpName {
        self.row(op).name.expect("an operation that wasn't erased")
    }
    /// Where the operation came from.
    #[must_use]
    pub fn loc(&self, op: OpId) -> Loc {
        self.row(op).loc
    }
    /// The attributes that the operation's declaration names, as a dictionary.
    #[must_use]
    pub fn properties(&self, op: OpId) -> Option<Attr> {
        self.row(op).properties
    }
    /// All other attributes, as a dictionary.
    #[must_use]
    pub fn attrs(&self, op: OpId) -> Attr {
        self.row(op).attrs.unwrap_or(Attr::EMPTY)
    }
    fn uses_of_op(&self, op: OpId) -> &[Use] {
        let row = self.row(op);
        self.uses.slice(row.operands as usize, row.operand_count as usize)
    }
    /// How many operands the operation has.
    #[must_use]
    pub fn operand_count(&self, op: OpId) -> usize {
        self.row(op).operand_count as usize
    }
    /// The operand at an index.
    #[must_use]
    pub fn operand(&self, op: OpId, index: usize) -> ValueId {
        self.uses_of_op(op)[index].value.expect("an operand that is there")
    }
    /// The operands.
    pub fn operands(&self, op: OpId) -> impl ExactSizeIterator<Item = ValueId> + Clone + '_ {
        self.uses_of_op(op).iter().map(|one| one.value.expect("an operand that is there"))
    }
    /// How many results the operation has.
    #[must_use]
    pub fn result_count(&self, op: OpId) -> usize {
        self.row(op).result_count as usize
    }
    /// The result at an index.
    #[must_use]
    pub fn result(&self, op: OpId, index: usize) -> ValueId {
        assert!(index < self.result_count(op), "a result that is there");
        ValueId::new(self.row(op).results as usize + index)
    }
    /// The results.
    pub fn results(&self, op: OpId) -> impl ExactSizeIterator<Item = ValueId> + Clone + use<> {
        let row = self.row(op);
        let start = row.results as usize;
        (start..start + row.result_count as usize).map(ValueId::new)
    }
    /// The blocks that the operation can jump to.
    #[must_use]
    pub fn successors(&self, op: OpId) -> &[BlockId] {
        self.extra(op).map_or(&[], |extra| &extra.successors)
    }
    /// The operation's regions. For a stub, look at its body.
    #[must_use]
    pub fn regions(&self, op: OpId) -> &[RegionId] {
        self.extra(op).map_or(&[], |extra| &extra.regions)
    }
    /// The block that the operation is in.
    #[must_use]
    pub fn block_of(&self, op: OpId) -> Option<BlockId> {
        self.row(op).block
    }
    /// The next operation in the block.
    #[must_use]
    pub fn next(&self, op: OpId) -> Option<OpId> {
        self.row(op).next
    }
    /// The operation before this one in the block.
    #[must_use]
    pub fn previous(&self, op: OpId) -> Option<OpId> {
        self.row(op).previous
    }
    /// The operation around this one, in this body.
    #[must_use]
    pub fn parent(&self, op: OpId) -> Option<OpId> {
        self.regions[self.region_of(self.block_of(op)?)?].owner
    }
    /// Whether `inner` is `outer` or is somewhere inside it.
    #[must_use]
    pub fn encloses(&self, outer: OpId, inner: OpId) -> bool {
        std::iter::successors(Some(inner), |&op| self.parent(op)).any(|op| op == outer)
    }
    /// How many operations there are, without those of the bodies inside.
    #[must_use]
    pub fn op_count(&self) -> usize {
        self.ops.ids().filter(|&op| self.is_alive(op)).count()
    }

    // ---- Reading values, blocks and regions -----------------------------------------------------

    /// The type of a value.
    #[must_use]
    pub fn type_of(&self, value: ValueId) -> Type {
        self.values[value].ty
    }
    /// What gives a value.
    #[must_use]
    pub fn source(&self, value: ValueId) -> Source {
        self.values[value].source
    }
    /// The operation that gives a value, if it isn't an argument.
    #[must_use]
    pub fn maker(&self, value: ValueId) -> Option<OpId> {
        if let Source::Op(op) = self.source(value) { Some(op) } else { None }
    }
    /// The value's place among the results or arguments.
    #[must_use]
    pub fn index(&self, value: ValueId) -> usize {
        self.values[value].index as usize
    }
    /// The block in which a value is made.
    #[must_use]
    pub fn home(&self, value: ValueId) -> Option<BlockId> {
        match self.source(value) {
            Source::Op(op) => self.block_of(op),
            Source::Block(block) => Some(block),
        }
    }
    /// The operands that a value is used as, the newest first: the operation and the index.
    pub fn uses(&self, value: ValueId) -> impl Iterator<Item = (OpId, usize)> + '_ {
        std::iter::successors(self.values[value].first_use, |&one| self.uses[one].next).map(|one| {
            let owner = self.uses[one].owner;
            (owner, one.row() - self.row(owner).operands as usize)
        })
    }
    /// The operations that can jump to a block, with the index among their successors, the newest
    /// first. This looks at every operation of the body.
    pub fn block_uses(&self, block: BlockId) -> impl Iterator<Item = (OpId, usize)> + '_ {
        let has_more = |op: &OpId| self.row(*op).extra.is_some();
        self.ops.ids().rev().filter(has_more).flat_map(move |op| {
            let places = self.successors(op).iter().enumerate();
            places.filter(move |&(_, &next)| next == block).map(move |(index, _)| (op, index))
        })
    }
    /// Whether nothing uses the value.
    #[must_use]
    pub fn is_unused(&self, value: ValueId) -> bool {
        self.values[value].first_use.is_none()
    }
    /// Whether exactly one operand is the value.
    #[must_use]
    pub fn has_one_use(&self, value: ValueId) -> bool {
        self.values[value].first_use.is_some_and(|one| self.uses[one].next.is_none())
    }
    /// Whether nothing uses any result.
    #[must_use]
    pub fn all_unused(&self, op: OpId) -> bool {
        self.results(op).all(|value| self.is_unused(value))
    }
    /// The arguments of a block.
    #[must_use]
    pub fn args(&self, block: BlockId) -> &[ValueId] {
        &self.blocks[block].args
    }
    /// Where an argument came from.
    #[must_use]
    pub fn arg_loc(&self, block: BlockId, index: usize) -> Loc {
        self.blocks[block].arg_locs[index]
    }
    /// The first operation of a block.
    #[must_use]
    pub fn first_op(&self, block: BlockId) -> Option<OpId> {
        self.blocks[block].first
    }
    /// The last operation of a block.
    #[must_use]
    pub fn last_op(&self, block: BlockId) -> Option<OpId> {
        self.blocks[block].last
    }
    /// The operations of a block, in order. A stub is given as itself.
    pub fn block_ops(&self, block: BlockId) -> impl Iterator<Item = OpId> + Clone + '_ {
        std::iter::successors(self.first_op(block), |&op| self.next(op))
    }
    /// The region that a block is in.
    #[must_use]
    pub fn region_of(&self, block: BlockId) -> Option<RegionId> {
        self.blocks[block].region
    }
    /// The next block of the region.
    #[must_use]
    pub fn next_block(&self, block: BlockId) -> Option<BlockId> {
        self.blocks[block].next
    }
    /// The block before this one.
    #[must_use]
    pub fn previous_block(&self, block: BlockId) -> Option<BlockId> {
        self.blocks[block].previous
    }
    /// Whether the block wasn't erased.
    #[must_use]
    pub fn is_block_alive(&self, block: BlockId) -> bool {
        self.blocks.get(block).is_some_and(|row| !row.erased)
    }
    /// The first block of a region, where control enters.
    #[must_use]
    pub fn entry(&self, region: RegionId) -> Option<BlockId> {
        self.regions[region].first
    }
    /// The last block of a region.
    #[must_use]
    pub fn last_block(&self, region: RegionId) -> Option<BlockId> {
        self.regions[region].last
    }
    /// The only block of a region.
    #[must_use]
    pub fn single_block(&self, region: RegionId) -> Option<BlockId> {
        self.entry(region).filter(|&block| self.last_block(region) == Some(block))
    }
    /// The blocks of a region, in order.
    pub fn region_blocks(&self, region: RegionId) -> impl Iterator<Item = BlockId> + Clone + '_ {
        std::iter::successors(self.entry(region), |&block| self.next_block(block))
    }
    /// The operations in the blocks of a region, without those inside them.
    pub fn region_ops(&self, region: RegionId) -> impl Iterator<Item = OpId> + Clone + '_ {
        self.region_blocks(region).flat_map(|block| self.block_ops(block))
    }
    /// The operation that holds a region, if one was made with it.
    #[must_use]
    pub fn owner(&self, region: RegionId) -> Option<OpId> {
        self.regions[region].owner
    }
    /// The region around another one, in this body.
    #[must_use]
    pub fn outer_region(&self, region: RegionId) -> Option<RegionId> {
        self.region_of(self.block_of(self.owner(region)?)?)
    }
    /// Whether an operation is in a region, or in one inside it.
    #[must_use]
    pub fn is_in(&self, op: OpId, region: RegionId) -> bool {
        let first = self.block_of(op).and_then(|block| self.region_of(block));
        std::iter::successors(first, |&at| self.outer_region(at)).any(|at| at == region)
    }
    /// The blocks that a block's last operation can jump to.
    #[must_use]
    pub fn block_successors(&self, block: BlockId) -> &[BlockId] {
        self.last_op(block).map_or(&[], |op| self.successors(op))
    }
    /// For each block of a region, the blocks that jump to it, each as often as it does.
    #[must_use]
    pub fn predecessors(&self, region: RegionId) -> FxHashMap<BlockId, SmallVec<[BlockId; 2]>> {
        let mut all = FxHashMap::<_, SmallVec<_>>::default();
        for block in self.region_blocks(region) {
            for &next in self.block_successors(block) {
                all.entry(next).or_default().push(block);
            }
        }
        all
    }
    /// Whether `a` comes before `b` in the same block. Works in any case, and at once if the block
    /// was put [in order](Body::number_block).
    #[must_use]
    pub fn is_before(&self, a: OpId, b: OpId) -> bool {
        let block = self.block_of(a);
        debug_assert_eq!(block, self.block_of(b));
        if block.is_some_and(|block| self.blocks[block].in_order) {
            return self.row(a).order < self.row(b).order;
        }
        let mut later = std::iter::successors(self.next(a), |&op| self.next(op));
        later.any(|op| op == b)
    }
    /// Numbers the operations of a block, so that [`Body::is_before`] needs no search.
    pub fn number_block(&mut self, block: BlockId) {
        if self.blocks[block].in_order {
            return;
        }
        let mut at = self.first_op(block);
        for order in 0.. {
            let Some(op) = at else { break };
            self.ops[op].order = order;
            at = self.next(op);
        }
        self.blocks[block].in_order = true;
    }
    /// The operations inside a region, each after the one around it, in the order of the text.
    #[must_use]
    pub fn ops_inside(&self, region: RegionId) -> Vec<OpId> {
        let mut found = Vec::new();
        self.collect(region, &mut found);
        found
    }
    fn collect(&self, region: RegionId, found: &mut Vec<OpId>) {
        for op in self.region_ops(region) {
            found.push(op);
            self.regions(op).iter().for_each(|&inner| self.collect(inner, found));
        }
    }

    /// An operation and all inside it in this body, in the order of the text.
    #[must_use]
    pub fn with_inside(&self, op: OpId) -> Vec<OpId> {
        let inside = self.regions(op).iter().flat_map(|&region| self.ops_inside(region));
        std::iter::once(op).chain(inside).collect()
    }
    /// The blocks of an operation's regions.
    #[must_use]
    pub fn blocks_in(&self, op: OpId) -> Vec<BlockId> {
        self.regions(op).iter().flat_map(|&region| self.region_blocks(region)).collect()
    }
    /// The operands of an operation and of all inside it.
    #[must_use]
    pub fn values_used(&self, op: OpId) -> Vec<ValueId> {
        self.with_inside(op).into_iter().flat_map(|op| self.operands(op)).collect()
    }

    // ---- Making things --------------------------------------------------------------------------

    /// Makes an empty region. An operation has to be made with it.
    pub fn new_region(&mut self) -> RegionId {
        self.regions.push(RegionRow { owner: None, first: None, last: None })
    }
    /// Makes a block that is in no region yet.
    pub fn new_block(&mut self) -> BlockId {
        self.blocks.push(BlockRow::default())
    }
    /// Makes a block at the end of a region.
    pub fn append_block(&mut self, region: RegionId) -> BlockId {
        let block = self.new_block();
        self.put_block(block, region, None);
        block
    }
    /// Puts a block into a region, before another block or at the end.
    pub fn put_block(&mut self, block: BlockId, region: RegionId, before: Option<BlockId>) {
        debug_assert!(self.blocks[block].region.is_none());
        let previous = match before {
            Some(before) => self.blocks[before].previous,
            None => self.regions[region].last,
        };
        let row = &mut self.blocks[block];
        (row.region, row.previous, row.next) = (Some(region), previous, before);
        match previous {
            Some(previous) => self.blocks[previous].next = Some(block),
            None => self.regions[region].first = Some(block),
        }
        match before {
            Some(before) => self.blocks[before].previous = Some(block),
            None => self.regions[region].last = Some(block),
        }
    }
    /// Takes a block out of its region, and keeps what is in it.
    pub fn detach_block(&mut self, block: BlockId) {
        let row = &mut self.blocks[block];
        let (region, previous, next) = (row.region.take(), row.previous.take(), row.next.take());
        let Some(region) = region else { return };
        match previous {
            Some(previous) => self.blocks[previous].next = next,
            None => self.regions[region].first = next,
        }
        match next {
            Some(next) => self.blocks[next].previous = previous,
            None => self.regions[region].last = previous,
        }
    }
    /// Moves every block of one region to another, before a block or at the end.
    pub fn move_blocks(&mut self, from: RegionId, to: RegionId, before: Option<BlockId>) {
        while let Some(block) = self.entry(from) {
            self.detach_block(block);
            self.put_block(block, to, before);
        }
    }
    /// Adds an argument to a block.
    pub fn add_arg(&mut self, block: BlockId, ty: Type, loc: Loc) -> ValueId {
        self.insert_arg(block, self.args(block).len(), ty, loc)
    }
    /// Puts an argument at an index among a block's arguments.
    pub fn insert_arg(&mut self, block: BlockId, index: usize, ty: Type, loc: Loc) -> ValueId {
        let source = Source::Block(block);
        let value = self.values.push(ValueRow { ty, source, index: 0, first_use: None });
        self.blocks[block].args.insert(index, value);
        self.blocks[block].arg_locs.insert(index, loc);
        self.number_args(block, index);
        value
    }
    /// Takes an argument away. Nothing may use it.
    pub fn erase_arg(&mut self, block: BlockId, index: usize) {
        let value = self.blocks[block].args.remove(index);
        self.blocks[block].arg_locs.remove(index);
        debug_assert!(self.is_unused(value), "an argument that is used can't go");
        self.number_args(block, index);
    }
    fn number_args(&mut self, block: BlockId, from: usize) {
        for index in from..self.blocks[block].args.len() {
            let value = self.blocks[block].args[index];
            self.values[value].index = number(index);
        }
    }
    /// Sets where an argument came from.
    pub fn set_arg_loc(&mut self, block: BlockId, index: usize, loc: Loc) {
        self.blocks[block].arg_locs[index] = loc;
    }

    /// Makes an operation that is in no block yet.
    pub fn create(&mut self, state: OpState) -> OpId {
        let extra = (!state.successors.is_empty() || !state.regions.is_empty()).then(|| {
            let (successors, regions) = (state.successors, state.regions);
            self.extras.push(Extra { successors, regions, child: None })
        });
        let op = self.ops.push(OpRow {
            name: Some(state.name),
            properties: state.properties,
            attrs: state.attrs.filter(|&attrs| attrs != Attr::EMPTY),
            loc: state.loc,
            block: None,
            previous: None,
            next: None,
            operands: number(self.uses.len()),
            operand_count: number(state.operands.len()),
            results: number(self.values.len()),
            result_count: number(state.results.len()),
            extra,
            order: 0,
        });
        for value in state.operands {
            self.new_use(op, value);
        }
        for (ty, index) in state.results.into_iter().zip(0..) {
            self.values.push(ValueRow { ty, source: Source::Op(op), index, first_use: None });
        }
        if let Some(extra) = extra {
            for at in 0..self.extras[extra].regions.len() {
                let region = self.extras[extra].regions[at];
                self.regions[region].owner = Some(op);
            }
        }
        op
    }
    /// Makes an operation at a place.
    pub fn insert(&mut self, state: OpState, at: Place) -> OpId {
        let op = self.create(state);
        self.put(op, at);
        op
    }
    /// Makes a stub for a body, in no block yet.
    pub fn create_stub(&mut self, child: Arc<Body>) -> OpId {
        let state = OpState::new(child.name(child.root()), child.loc(child.root()));
        let op = self.create(state);
        let extra = Extra { child: Some(child), ..Extra::default() };
        self.ops[op].extra = Some(self.extras.push(extra));
        op
    }
    fn new_use(&mut self, owner: OpId, value: ValueId) {
        let one = self.uses.push(Use { value: Some(value), owner, previous: None, next: None });
        self.hook(one, value);
    }
    /// Puts an operand at the front of its value's list of uses, as MLIR does.
    fn hook(&mut self, one: UseId, value: ValueId) {
        let next = self.values[value].first_use.replace(one);
        let row = &mut self.uses[one];
        (row.value, row.next, row.previous) = (Some(value), next, None);
        if let Some(next) = next {
            self.uses[next].previous = Some(one);
        }
    }
    fn unhook(&mut self, one: UseId) {
        let Use { value, previous, next, .. } = self.uses[one];
        let Some(value) = value else { return };
        match previous {
            Some(previous) => self.uses[previous].next = next,
            None => self.values[value].first_use = next,
        }
        if let Some(next) = next {
            self.uses[next].previous = previous;
        }
        self.uses[one].value = None;
    }

    // ---- Changing operations --------------------------------------------------------------------

    /// Puts an operation that is in no block at a place.
    pub fn put(&mut self, op: OpId, at: Place) {
        debug_assert!(self.block_of(op).is_none(), "take it out first");
        let (block, previous, next) = match at {
            Place::Before(next) => (self.block_of(next), self.previous(next), Some(next)),
            Place::After(previous) => {
                (self.block_of(previous), Some(previous), self.next(previous))
            }
            Place::Start(block) => (Some(block), None, self.first_op(block)),
            Place::End(block) => (Some(block), self.last_op(block), None),
        };
        let block = block.expect("a place in a block");
        let row = &mut self.ops[op];
        (row.block, row.previous, row.next) = (Some(block), previous, next);
        self.link(block, previous, next, Some(op), Some(op));
        // Adding at the end, which is what a reader does, keeps the order.
        match previous {
            Some(last) if next.is_none() && self.blocks[block].in_order => {
                self.ops[op].order = self.ops[last].order + 1;
            }
            _ => self.blocks[block].in_order = previous.is_none() && next.is_none(),
        }
    }
    /// Makes `previous` point forward to `first`, and `next` back to `last`.
    fn link(
        &mut self,
        block: BlockId,
        previous: Option<OpId>,
        next: Option<OpId>,
        first: Option<OpId>,
        last: Option<OpId>,
    ) {
        match previous {
            Some(previous) => self.ops[previous].next = first,
            None => self.blocks[block].first = first,
        }
        match next {
            Some(next) => self.ops[next].previous = last,
            None => self.blocks[block].last = last,
        }
    }
    /// Takes an operation out of its block, and keeps it.
    pub fn detach(&mut self, op: OpId) {
        let row = &mut self.ops[op];
        let (block, previous, next) = (row.block.take(), row.previous.take(), row.next.take());
        if let Some(block) = block {
            self.link(block, previous, next, next, previous);
        }
    }
    /// Moves an operation to another place.
    pub fn move_op(&mut self, op: OpId, to: Place) {
        if to == Place::Before(op) || to == Place::After(op) {
            return;
        }
        self.detach(op);
        self.put(op, to);
    }
    /// Gives an operation one more region, which has no owner yet.
    pub fn add_region(&mut self, op: OpId, region: RegionId) {
        debug_assert!(self.regions[region].owner.is_none(), "take it away from the other first");
        self.regions[region].owner = Some(op);
        let extra = self.ops[op].extra.unwrap_or_else(|| self.extras.push(Extra::default()));
        self.ops[op].extra = Some(extra);
        self.extras[extra].regions.push(region);
    }
    /// Takes a region away from the operation that holds it, and keeps what is in it.
    pub fn detach_region(&mut self, region: RegionId) {
        let Some(owner) = self.regions[region].owner.take() else { return };
        let extra = self.ops[owner].extra.expect("the owner has a list of its regions");
        self.extras[extra].regions.retain(|&mut other| other != region);
    }
    /// Sets all blocks that the operation can jump to, which may be more or fewer than before.
    pub fn set_successors(&mut self, op: OpId, blocks: &[BlockId]) {
        let extra = self.ops[op].extra.unwrap_or_else(|| self.extras.push(Extra::default()));
        self.ops[op].extra = Some(extra);
        self.extras[extra].successors = SmallVec::from_slice(blocks);
    }
    /// Erases an operation and all that is inside it. Nothing outside may use its results.
    pub fn erase(&mut self, op: OpId) {
        self.drop_uses_inside(op);
        self.forget(op);
    }
    /// Lets go of all operands of an operation and of what is inside it.
    fn drop_uses_inside(&mut self, op: OpId) {
        self.set_operands(op, &[]);
        for region in SmallVec::<[RegionId; 2]>::from_slice(self.regions(op)) {
            for inner in self.ops_inside(region) {
                self.set_operands(inner, &[]);
            }
        }
    }
    fn forget(&mut self, op: OpId) {
        debug_assert!(self.all_unused(op), "an operation whose results are used can't go");
        self.detach(op);
        for region in SmallVec::<[RegionId; 2]>::from_slice(self.regions(op)) {
            while let Some(block) = self.entry(region) {
                self.forget_block(block);
            }
        }
        let row = &mut self.ops[op];
        row.name = None;
        if let Some(extra) = row.extra.take() {
            self.extras[extra] = Extra::default();
        }
    }
    fn forget_block(&mut self, block: BlockId) {
        // From the end, so that each use goes before what it uses.
        while let Some(op) = self.last_op(block) {
            self.forget(op);
        }
        self.detach_block(block);
        self.blocks[block].erased = true;
    }
    /// Erases a block and what is in it. Nothing outside may use its values.
    pub fn erase_block(&mut self, block: BlockId) {
        for op in self.block_ops(block).collect::<Vec<_>>() {
            self.drop_uses_inside(op);
        }
        self.forget_block(block);
    }
    /// Erases blocks that may use each other's values.
    pub fn erase_blocks(&mut self, blocks: &[BlockId]) {
        for &block in blocks {
            for op in self.block_ops(block).collect::<Vec<_>>() {
                self.drop_uses_inside(op);
            }
        }
        for &block in blocks {
            self.forget_block(block);
        }
    }

    /// Sets the operand at an index.
    pub fn set_operand(&mut self, op: OpId, index: usize, value: ValueId) {
        assert!(index < self.operand_count(op), "an operand that is there");
        let one = UseId::new(self.row(op).operands as usize + index);
        self.unhook(one);
        self.hook(one, value);
    }
    /// Sets all operands, which may be more or fewer than before.
    pub fn set_operands(&mut self, op: OpId, values: &[ValueId]) {
        let (start, old) = (self.row(op).operands as usize, self.operand_count(op));
        for at in start..start + old {
            self.unhook(UseId::new(at));
        }
        if values.len() <= old {
            for (&value, at) in values.iter().zip(start..) {
                self.hook(UseId::new(at), value);
            }
        } else {
            self.ops[op].operands = number(self.uses.len());
            for &value in values {
                self.new_use(op, value);
            }
        }
        self.ops[op].operand_count = number(values.len());
    }
    /// Uses `new` wherever `old` was used.
    pub fn replace_uses(&mut self, old: ValueId, new: ValueId) {
        self.replace_uses_if(old, new, |_, _| true);
    }
    /// Uses `new` for `old` in the operands that the test accepts.
    pub fn replace_uses_if(
        &mut self,
        old: ValueId,
        new: ValueId,
        accept: impl Fn(&Self, OpId) -> bool,
    ) {
        if old == new {
            return;
        }
        let mut at = self.values[old].first_use;
        while let Some(one) = at {
            at = self.uses[one].next;
            if accept(self, self.uses[one].owner) {
                self.unhook(one);
                self.hook(one, new);
            }
        }
    }
    /// Changes the type of a value.
    pub fn set_type(&mut self, value: ValueId, ty: Type) {
        self.values[value].ty = ty;
    }
    /// Sets the attributes that the declaration names.
    pub fn set_properties(&mut self, op: OpId, properties: Option<Attr>) {
        self.ops[op].properties = properties;
    }
    /// Sets all other attributes.
    pub fn set_attrs(&mut self, op: OpId, attrs: Attr) {
        self.ops[op].attrs = (attrs != Attr::EMPTY).then_some(attrs);
    }
    /// Sets one attribute, which is a property if the declaration names it.
    pub fn set_attr(&mut self, cx: &Context, op: OpId, name: &str, value: Attr) {
        self.change_attr(cx, op, name, Some(value));
    }
    /// Takes one attribute away.
    pub fn remove_attr(&mut self, cx: &Context, op: OpId, name: &str) {
        self.change_attr(cx, op, name, None);
    }
    fn change_attr(&mut self, cx: &Context, op: OpId, name: &str, value: Option<Attr>) {
        if let Some(child) = self.child_mut(op) {
            return child.change_attr(cx, child.root(), name, value);
        }
        let def = cx.op_def(self.name(op));
        let is_property = def.is_some_and(|def| def.properties.iter().any(|own| own == name));
        let old = if is_property { self.properties(op) } else { Some(self.attrs(op)) };
        let name = cx.str(name);
        let mut entries = old.map_or(Vec::new(), |old| cx.entries(old).to_vec());
        entries.retain(|entry| entry.0 != name);
        entries.extend(value.map(|value| (name, value)));
        let new = cx.dict(entries);
        if is_property { self.set_properties(op, Some(new)) } else { self.set_attrs(op, new) }
    }
    /// Says which kind of operation it is.
    pub fn set_name(&mut self, op: OpId, name: OpName) {
        self.ops[op].name = Some(name);
    }
    /// Sets where the operation came from.
    pub fn set_loc(&mut self, op: OpId, loc: Loc) {
        self.ops[op].loc = loc;
    }
    /// Sets one of the blocks that the operation can jump to.
    pub fn set_successor(&mut self, op: OpId, index: usize, block: BlockId) {
        let extra = self.row(op).extra.expect("a successor that is there");
        self.extras[extra].successors[index] = block;
    }

    /// Moves an operation and all after it to a new block, which is put after the old one.
    pub fn split_block(&mut self, at: OpId) -> BlockId {
        let block = self.block_of(at).expect("an operation in a block");
        let new = self.new_block();
        if let Some(region) = self.region_of(block) {
            self.put_block(new, region, self.next_block(block));
        }
        self.move_tail(at, new);
        new
    }
    /// Moves an operation and all after it to the end of a block.
    pub fn move_tail(&mut self, first: OpId, to: BlockId) {
        let mut at = Some(first);
        while let Some(op) = at {
            at = self.next(op);
            self.detach(op);
            self.put(op, Place::End(to));
        }
    }

    // ---- Putting bodies together ----------------------------------------------------------------

    /// Takes in all that is in another body, which is then in no block here.
    pub fn absorb(&mut self, other: Self) -> Shift {
        let by = Shift {
            ops: self.ops.len(),
            uses: self.uses.len(),
            values: self.values.len(),
            blocks: self.blocks.len(),
            regions: self.regions.len(),
            extras: self.extras.len(),
        };
        let op = |id: Option<OpId>| id.map(|id| by.op(id));
        let block = |id: Option<BlockId>| id.map(|id| by.block(id));
        self.ops.extend(other.ops.into_rows().map(|row| OpRow {
            block: block(row.block),
            previous: op(row.previous),
            next: op(row.next),
            operands: number(row.operands as usize + by.uses),
            results: number(row.results as usize + by.values),
            extra: row.extra.map(|id| later(id, by.extras)),
            ..row
        }));
        self.uses.extend(other.uses.into_rows().map(|row| Use {
            value: row.value.map(|id| by.value(id)),
            owner: by.op(row.owner),
            previous: row.previous.map(|id| later(id, by.uses)),
            next: row.next.map(|id| later(id, by.uses)),
        }));
        self.absorb_values(other.values, by);
        self.regions.extend(other.regions.into_rows().map(|row| RegionRow {
            owner: op(row.owner),
            first: block(row.first),
            last: block(row.last),
        }));
        self.absorb_blocks(other.blocks, by);
        self.extras.extend(other.extras.into_rows().map(|mut row| {
            row.successors.iter_mut().for_each(|id| *id = by.block(*id));
            row.regions.iter_mut().for_each(|id| *id = by.region(*id));
            row
        }));
        self.value_names
            .extend(other.value_names.into_iter().map(|(id, name)| (by.value(id), name)));
        self.block_names
            .extend(other.block_names.into_iter().map(|(id, name)| (by.block(id), name)));
        by
    }
    fn absorb_values(&mut self, values: Table<ValueId, ValueRow>, by: Shift) {
        self.values.extend(values.into_rows().map(|row| ValueRow {
            source: match row.source {
                Source::Op(op) => Source::Op(by.op(op)),
                Source::Block(block) => Source::Block(by.block(block)),
            },
            first_use: row.first_use.map(|id| later(id, by.uses)),
            ..row
        }));
    }
    fn absorb_blocks(&mut self, blocks: Table<BlockId, BlockRow>, by: Shift) {
        self.blocks.extend(blocks.into_rows().map(|mut row| {
            row.args.iter_mut().for_each(|id| *id = by.value(*id));
            BlockRow {
                region: row.region.map(|id| by.region(id)),
                previous: row.previous.map(|id| by.block(id)),
                next: row.next.map(|id| by.block(id)),
                first: row.first.map(|id| by.op(id)),
                last: row.last.map(|id| by.op(id)),
                ..row
            }
        }));
    }
    /// Takes in the body that a stub stands for. Its root takes the stub's place.
    pub fn absorb_child(&mut self, stub: OpId) -> Option<Shift> {
        let child = self.take_child(stub)?;
        let by = self.absorb(Arc::unwrap_or_clone(child));
        if self.block_of(stub).is_some() {
            self.put(by.op(OpId::new(0)), Place::Before(stub));
        }
        self.forget(stub);
        Some(by)
    }

    // ---- Names ----------------------------------------------------------------------------------

    /// The name that a value should have in a text, without the `%`.
    #[must_use]
    pub fn value_name(&self, value: ValueId) -> Option<Str> {
        self.value_names.get(&value).copied()
    }
    /// The name that a block should have in a text, without the `^`.
    #[must_use]
    pub fn block_name(&self, block: BlockId) -> Option<Str> {
        self.block_names.get(&block).copied()
    }
    /// Sets the name that a value should have in a text.
    pub fn set_value_name(&mut self, value: ValueId, name: Option<Str>) {
        match name {
            Some(name) => self.value_names.insert(value, name),
            None => self.value_names.remove(&value),
        };
    }
    /// Sets the name that a block should have in a text.
    pub fn set_block_name(&mut self, block: BlockId, name: Option<Str>) {
        match name {
            Some(name) => self.block_names.insert(block, name),
            None => self.block_names.remove(&block),
        };
    }

    // ---- Copying --------------------------------------------------------------------------------

    /// Copies an operation and what is in it, from this body or from another one. The copy is in no
    /// block yet. Operands without an entry in the mapping stay the same.
    pub fn copy_op(&mut self, from: Option<&Self>, op: OpId, map: &mut Mapping) -> OpId {
        let new = self.copy_outside(from, op, map);
        for (old, new) in self.regions_to_fill(from, op, new) {
            self.copy_blocks(from, old, new, None, map);
        }
        new
    }
    /// Copies an operation with empty regions.
    fn copy_outside(&mut self, from: Option<&Self>, op: OpId, map: &mut Mapping) -> OpId {
        let source = from.unwrap_or(self);
        if let Some(child) = source.share_child(op) {
            return self.create_stub(child);
        }
        let mut state = source.state_of(op, map);
        let old_results = source.results(op);
        state.regions = (0..source.regions(op).len()).map(|_| self.new_region()).collect();
        let new = self.create(state);
        map.values.extend(old_results.zip(self.results(new)));
        new
    }
    /// The regions of an operation, each with the empty one of its copy. A copied stub shares all
    /// that is inside, so nothing is left to fill.
    fn regions_to_fill(
        &self,
        from: Option<&Self>,
        old: OpId,
        new: OpId,
    ) -> SmallVec<[(RegionId, RegionId); 2]> {
        let source = from.unwrap_or(self);
        if source.child(old).is_some() {
            return SmallVec::new();
        }
        source.regions(old).iter().copied().zip(self.regions(new).iter().copied()).collect()
    }
    /// What an operation was made from, without its regions.
    pub(crate) fn state_of(&self, op: OpId, map: &Mapping) -> OpState {
        let row = self.row(op);
        let value = |old: ValueId| map.values.get(&old).copied().unwrap_or(old);
        let block = |old: &BlockId| map.blocks.get(old).copied().unwrap_or(*old);
        OpState {
            name: self.name(op),
            loc: row.loc,
            operands: self.operands(op).map(value).collect(),
            results: self.results(op).map(|result| self.type_of(result)).collect(),
            properties: row.properties,
            attrs: row.attrs,
            successors: self.successors(op).iter().map(block).collect(),
            regions: SmallVec::new(),
        }
    }
    /// Copies the blocks of a region into another, before a block or at the end.
    pub fn copy_blocks(
        &mut self,
        from: Option<&Self>,
        region: RegionId,
        to: RegionId,
        before: Option<BlockId>,
        map: &mut Mapping,
    ) {
        // A list and not a call for each level, because deep nesting would use up the stack.
        let mut inside = self.copy_level(from, region, (to, before), map);
        while let Some((old, new)) = inside.pop() {
            inside.extend(self.copy_level(from, old, (new, None), map));
        }
    }
    /// Copies the blocks of a region with operations whose regions are empty. The result lists
    /// what belongs in those. It comes last, because it can use a value that is made further down.
    fn copy_level(
        &mut self,
        from: Option<&Self>,
        region: RegionId,
        (to, before): (RegionId, Option<BlockId>),
        map: &mut Mapping,
    ) -> Vec<(RegionId, RegionId)> {
        let old_blocks: Vec<_> = from.unwrap_or(self).region_blocks(region).collect();
        // All blocks and arguments come first, because an operation can name a later block.
        for &old in &old_blocks {
            let new = self.new_block();
            self.put_block(new, to, before);
            map.blocks.insert(old, new);
            for index in 0..from.unwrap_or(self).args(old).len() {
                self.copy_arg(from, old, index, new, map);
            }
        }
        let mut copies = Vec::new();
        for old in old_blocks {
            for op in from.unwrap_or(self).block_ops(old).collect::<Vec<_>>() {
                let copy = self.copy_outside(from, op, map);
                self.put(copy, Place::End(map.blocks[&old]));
                copies.push((op, copy));
            }
        }
        let mut inside = Vec::new();
        for (old, copy) in copies {
            self.repair_operands(from, old, copy, map);
            inside.extend(self.regions_to_fill(from, old, copy));
        }
        inside
    }
    fn copy_arg(
        &mut self,
        from: Option<&Self>,
        old: BlockId,
        index: usize,
        to: BlockId,
        map: &mut Mapping,
    ) {
        let source = from.unwrap_or(self);
        let arg = source.args(old)[index];
        let copy = self.add_arg(to, source.type_of(arg), source.arg_loc(old, index));
        map.values.insert(arg, copy);
    }
    /// An operand that was copied before the value it uses still names the old value.
    fn repair_operands(&mut self, from: Option<&Self>, old: OpId, copy: OpId, map: &Mapping) {
        for index in 0..self.operand_count(copy) {
            let new = map.values.get(&from.unwrap_or(self).operand(old, index)).copied();
            if let Some(new) = new.filter(|&new| new != self.operand(copy, index)) {
                self.set_operand(copy, index, new);
            }
        }
    }

    /// How many values and blocks were ever made, for tables beside the arena.
    pub(crate) fn table_sizes(&self) -> (usize, usize) {
        (self.values.len(), self.blocks.len())
    }
    /// Bytes that the arena takes, without the bodies inside.
    #[must_use]
    pub fn bytes(&self) -> usize {
        self.ops.len() * size_of::<OpRow>()
            + self.uses.len() * size_of::<Use>()
            + self.values.len() * size_of::<ValueRow>()
            + self.blocks.len() * size_of::<BlockRow>()
            + self.regions.len() * size_of::<RegionRow>()
            + self.extras.len() * size_of::<Extra>()
    }
}

/// An operation to read. It looks through stubs: the body is the one that holds the operation's
/// attributes and regions.
#[derive(Clone, Copy)]
pub struct OpRef<'a> {
    /// The body that the operation is in.
    pub body: &'a Body,
    /// The operation.
    pub id: OpId,
}

impl<'a> OpRef<'a> {
    /// The name of its kind.
    #[must_use]
    pub fn name(self) -> OpName {
        self.body.name(self.id)
    }
    /// Its declaration, if its dialect is known and has one.
    #[must_use]
    pub fn def(self, cx: &'a Context) -> Option<&'a OpDef> {
        cx.op_def(self.name())
    }
    /// Where it came from.
    #[must_use]
    pub fn loc(self) -> Loc {
        self.body.loc(self.id)
    }
    /// Its operands.
    pub fn operands(self) -> impl ExactSizeIterator<Item = ValueId> + Clone + 'a {
        self.body.operands(self.id)
    }
    /// Its results.
    pub fn results(self) -> impl ExactSizeIterator<Item = ValueId> + Clone + use<'a> {
        self.body.results(self.id)
    }
    /// The operand with this number.
    ///
    /// # Panics
    /// If there are fewer.
    #[must_use]
    pub fn operand(self, at: usize) -> ValueId {
        self.body.operand(self.id, at)
    }
    /// The operands with these numbers.
    pub fn operands_in(
        self,
        range: Range<usize>,
    ) -> impl ExactSizeIterator<Item = ValueId> + Clone + use<'a> {
        self.body.operands(self.id).skip(range.start).take(range.len())
    }
    /// The result with this number.
    ///
    /// # Panics
    /// If there are fewer.
    #[must_use]
    pub fn result(self, at: usize) -> ValueId {
        self.body.result(self.id, at)
    }
    /// The results with these numbers.
    pub fn results_in(
        self,
        range: Range<usize>,
    ) -> impl ExactSizeIterator<Item = ValueId> + Clone + use<'a> {
        self.results().skip(range.start).take(range.len())
    }
    /// The types of its operands.
    pub fn operand_types(self) -> impl ExactSizeIterator<Item = Type> + Clone + 'a {
        self.operands().map(move |value| self.body.type_of(value))
    }
    /// The types of its results.
    pub fn result_types(self) -> impl ExactSizeIterator<Item = Type> + Clone + use<'a> {
        self.results().map(move |value| self.body.type_of(value))
    }
    /// Its regions.
    #[must_use]
    pub fn regions(self) -> &'a [RegionId] {
        self.body.regions(self.id)
    }
    /// The arguments of the first block in the region with this number, or none if there is no such
    /// block.
    #[must_use]
    pub fn entry_args(self, region: usize) -> &'a [ValueId] {
        let entry = self.regions().get(region).and_then(|&region| self.body.entry(region));
        entry.map_or(&[], |entry| self.body.args(entry))
    }
    /// The blocks that it can jump to.
    #[must_use]
    pub fn successors(self) -> &'a [BlockId] {
        self.body.successors(self.id)
    }
    /// An attribute, whether its declaration names it or not.
    #[must_use]
    pub fn attr(self, cx: &Context, name: &str) -> Option<Attr> {
        let named = self.body.properties(self.id).and_then(|all| cx.entry(all, name));
        named.or_else(|| cx.entry(self.body.attrs(self.id), name))
    }
    /// The number in an attribute that holds one: an integer, a flag, or a case of an enum that is
    /// the only parameter of a declared attribute.
    #[must_use]
    pub fn case(self, cx: &Context, name: &str) -> Option<i64> {
        let attr = self.attr(cx, name)?;
        let number = match cx.attr_data(attr) {
            AttrData::Dialect { params, .. } => (*params.first()?)?,
            _ => attr,
        };
        let number = cx.as_int(number)?;
        // An `i1` counts as 1 when it is true.
        if number.width() == 1 { number.as_u64()?.try_into().ok() } else { number.as_i64() }
    }
    /// The numbers of an attribute `array<iN: ...>`, or none if it is missing.
    #[must_use]
    pub fn ints(self, cx: &Context, name: &str) -> Vec<i64> {
        self.attr(cx, name).and_then(|attr| cx.as_ints(attr)).unwrap_or_default()
    }
    /// The properties and the other attributes together, sorted by name.
    #[must_use]
    pub fn all_attrs(self, cx: &Context) -> Vec<(Str, Attr)> {
        let named = self.body.properties(self.id).map_or(&[][..], |all| cx.entries(all));
        let mut all = [named, cx.entries(self.body.attrs(self.id))].concat();
        all.sort_by_key(|entry| cx.text(entry.0));
        all
    }
    /// An error about it.
    #[must_use]
    pub fn error(self, cx: &Context, message: &str) -> Box<Diagnostic> {
        let error = Diagnostic::error(self.loc(), message);
        if !cx.shows_ops() {
            return error;
        }
        error.note(self.loc(), format!("see current operation: {}", self.show(cx)))
    }
    /// An error about it that begins with its name.
    #[must_use]
    pub fn op_error(self, cx: &Context, message: &str) -> Box<Diagnostic> {
        self.error(cx, &format!("'{}' op {message}", cx.op_name(self.name())))
    }
    /// The operation in the generic form, for messages. If that takes several lines, it begins on
    /// a new one.
    #[must_use]
    pub fn show(self, cx: &Context) -> String {
        let text = show_op(cx, self);
        if text.contains('\n') { format!("\n{text}") } else { text }
    }
    /// The operation around it, in the same body.
    #[must_use]
    pub fn parent(self) -> Option<Self> {
        Some(Self { id: self.body.parent(self.id)?, ..self })
    }
}
