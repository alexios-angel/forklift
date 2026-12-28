//! Tidies up the blocks of regions: what can't be reached or isn't used goes, and blocks that do the
//! same become one.
//!
//! What it does follows `mlir/lib/Transforms/Utils/RegionUtils.cpp` of LLVM 23.1.4.

use std::collections::BTreeSet;
use std::hash::{Hash as _, Hasher as _};

use forklift_ir::Context;
use forklift_ir::body::{BlockId, Body, OpId, OpRef, Place, RegionId, Source, ValueId};
use forklift_ir::dialect::Trait;
use forklift_ir::equal::is_same_kind;
use forklift_ir::location::Loc;
use forklift_ir::rewrite::{Listener, Rewriter};
use rustc_hash::{FxHashMap, FxHashSet, FxHasher};

/// Removes from a region, and from those inside it, what can't be reached and what isn't used. If
/// asked, blocks that do the same are merged. Tells whether that changed anything.
pub fn simplify(
    cx: &Context,
    body: &mut Body,
    listener: &mut dyn Listener,
    region: RegionId,
    merge: bool,
) -> bool {
    let mut changed = erase_unreachable(cx, body, listener, region, true);
    changed |= remove_dead(cx, body, listener, region);
    if merge {
        changed |= merge_same_blocks(cx, body, listener, region);
        changed |= drop_same_args(cx, body, listener, region);
    }
    changed
}

/// The regions of the operations in some blocks.
fn regions_in(body: &Body, blocks: impl IntoIterator<Item = BlockId>) -> Vec<RegionId> {
    let ops = blocks.into_iter().flat_map(|block| body.block_ops(block));
    ops.flat_map(|op| body.regions(op).iter().copied()).collect()
}

/// Erases the blocks that the start of their region doesn't lead to, if asked also in the regions
/// inside.
pub fn erase_unreachable(
    cx: &Context,
    body: &mut Body,
    listener: &mut dyn Listener,
    region: RegionId,
    deep: bool,
) -> bool {
    let mut open = vec![region];
    let mut changed = false;
    while let Some(region) = open.pop() {
        for block in unreachable(body, region) {
            forget_values(cx, body, listener, block);
            Rewriter::new(cx, body, listener, Place::End(block)).erase_block(block);
            changed = true;
        }
        if deep {
            open.extend(regions_in(body, body.region_blocks(region)));
        }
    }
    changed
}

/// The blocks of a region that its start doesn't lead to.
fn unreachable(body: &Body, region: RegionId) -> Vec<BlockId> {
    let several = body.single_block(region).is_none();
    let Some(entry) = body.entry(region).filter(|_| several) else { return Vec::new() };
    let reached: FxHashSet<_> = body.post_order(entry).into_iter().collect();
    body.region_blocks(region).filter(|block| !reached.contains(block)).collect()
}

/// Has nothing outside a block use what it makes. Only blocks that can't be reached either do.
fn forget_values(cx: &Context, body: &mut Body, listener: &mut dyn Listener, block: BlockId) {
    let ops: Vec<_> = body.block_ops(block).collect();
    let mut rewriter = Rewriter::new(cx, body, listener, Place::End(block));
    ops.into_iter().for_each(|op| rewriter.forget_results(op));
}

// ---- What isn't used ----------------------------------------------------------------------------

/// The operations and arguments that are known to be needed. An operation is, if any of its results
/// is.
#[derive(Default)]
struct Needed {
    ops: FxHashSet<OpId>,
    args: FxHashSet<ValueId>,
    changed: bool,
}

impl Needed {
    fn add_op(&mut self, op: OpId) {
        self.changed |= self.ops.insert(op);
    }
    fn add_arg(&mut self, arg: ValueId) {
        self.changed |= self.args.insert(arg);
    }
    /// Whether something that is needed uses a value. What a jump passes to an argument that isn't
    /// needed doesn't count.
    fn is_used(&self, cx: &Context, body: &Body, value: ValueId) -> bool {
        body.uses(value).any(|(user, operand)| {
            let user_ref = OpRef { body, id: user };
            let ends = user_ref.def(cx).is_some_and(|def| def.has(Trait::Terminator));
            let arg = if ends { user_ref.argument_for(cx, operand) } else { None };
            arg.is_none_or(|arg| self.args.contains(&arg)) && self.ops.contains(&user)
        })
    }
    fn look_at_region(&mut self, cx: &Context, body: &Body, region: RegionId) {
        let Some(entry) = body.entry(region) else { return };
        for block in body.post_order(entry) {
            let from_end = std::iter::successors(body.last_op(block), |&op| body.previous(op));
            from_end.for_each(|op| self.look_at_op(cx, body, op));
            // The arguments of the first block belong to the operation around it.
            let args = if block == entry { &[][..] } else { body.args(block) };
            args.iter().for_each(|&arg| self.look_at_arg(cx, body, arg));
        }
    }
    fn look_at_arg(&mut self, cx: &Context, body: &Body, arg: ValueId) {
        if !self.args.contains(&arg) && self.is_used(cx, body, arg) {
            self.add_arg(arg);
        }
    }
    fn look_at_op(&mut self, cx: &Context, body: &Body, op: OpId) {
        body.regions(op).iter().for_each(|&region| self.look_at_region(cx, body, region));
        let this = OpRef { body, id: op };
        if body.child(op).is_none() && this.def(cx).is_some_and(|def| def.has(Trait::Terminator)) {
            self.look_at_end(cx, this);
        } else if !self.ops.contains(&op)
            && (!body.op(op).is_removable(cx)
                || body.results(op).any(|value| self.is_used(cx, body, value)))
        {
            self.add_op(op);
        }
    }
    /// The end of a block is always needed, and so are the arguments that it makes itself.
    fn look_at_end(&mut self, cx: &Context, op: OpRef<'_>) {
        self.add_op(op.id);
        for (number, &block) in op.successors().iter().enumerate() {
            let args = op.body.args(block);
            let made = op.passed_to(cx, number).map_or(args.len(), |passed| passed.made);
            args[..made].iter().for_each(|&arg| self.add_arg(arg));
        }
    }
}

/// Erases the operations and arguments in a region whose values are never needed, also if they use
/// each other. Tells whether an operation went.
pub fn remove_dead(
    cx: &Context,
    body: &mut Body,
    listener: &mut dyn Listener,
    region: RegionId,
) -> bool {
    let mut needed = Needed { changed: true, ..Needed::default() };
    while std::mem::take(&mut needed.changed) {
        needed.look_at_region(cx, body, region);
    }
    erase_unneeded(cx, body, listener, region, &needed)
}

fn erase_unneeded(
    cx: &Context,
    body: &mut Body,
    listener: &mut dyn Listener,
    region: RegionId,
    needed: &Needed,
) -> bool {
    let Some(entry) = body.entry(region) else { return false };
    let several = body.single_block(region).is_none();
    let mut changed = false;
    for block in body.post_order(entry) {
        if let Some(end) = body.last_op(block).filter(|_| several) {
            stop_passing_unneeded(cx, body, end, needed);
        }
        for op in body.block_ops(block).collect::<Vec<_>>().into_iter().rev() {
            changed |= erase_op_if_unneeded(cx, body, listener, op, needed);
        }
    }
    for block in body.region_blocks(region).skip(1).collect::<Vec<_>>() {
        let args = body.args(block).iter().enumerate().rev();
        let gone = args.filter(|(_, arg)| !needed.args.contains(arg)).map(|(at, _)| at);
        gone.collect::<Vec<_>>().into_iter().for_each(|at| body.erase_arg(block, at));
    }
    changed
}

/// Erases an operation, or what isn't needed inside it. Tells whether an operation went.
fn erase_op_if_unneeded(
    cx: &Context,
    body: &mut Body,
    listener: &mut dyn Listener,
    op: OpId,
    needed: &Needed,
) -> bool {
    if !needed.ops.contains(&op) {
        let mut rewriter = Rewriter::new(cx, body, listener, Place::Before(op));
        rewriter.forget_results(op);
        rewriter.erase(op);
        return true;
    }
    let mut changed = false;
    for inner in body.regions(op).to_vec() {
        changed |= erase_unneeded(cx, body, listener, inner, needed);
    }
    changed
}

/// Has the end of a block pass on only what is needed.
fn stop_passing_unneeded(cx: &Context, body: &mut Body, end: OpId, needed: &Needed) {
    for number in (0..body.successors(end).len()).rev() {
        let this = OpRef { body, id: end };
        let Some(passed) = this.passed_to(cx, number) else { return };
        let args = &body.args(body.successors(end)[number])[passed.made..];
        let values = this.operands_in(passed.operands).zip(args);
        let kept: Vec<_> =
            values.filter(|(_, arg)| needed.args.contains(arg)).map(|(value, _)| value).collect();
        if kept.len() < args.len() {
            body.set_passed(cx, end, number, &kept);
        }
    }
}

// ---- Blocks that do the same --------------------------------------------------------------------

/// The jumps to each block of a region: the operation, and the block's number among its successors.
type Jumps = FxHashMap<BlockId, Vec<(OpId, usize)>>;

fn jumps_in(body: &Body, region: RegionId) -> Jumps {
    let mut jumps = Jumps::default();
    for end in body.region_blocks(region).filter_map(|block| body.last_op(block)) {
        for (number, &to) in body.successors(end).iter().enumerate() {
            jumps.entry(to).or_default().push((end, number));
        }
    }
    jumps
}

/// Whether what every jump to a block passes on can be changed.
fn can_pass_more(cx: &Context, body: &Body, jumps: &Jumps, block: BlockId) -> bool {
    let mut to_it = jumps.get(&block).into_iter().flatten();
    to_it.all(|&(end, number)| OpRef { body, id: end }.passed_to(cx, number).is_some())
}

/// Blocks that can become one, which is the first of them.
struct Cluster {
    hash: u64,
    first: BlockId,
    others: Vec<BlockId>,
    /// The operands that differ, by the numbers of the operation and of the operand. They have to
    /// become arguments.
    differing: BTreeSet<(usize, usize)>,
}

/// Merges blocks that do the same, also in the regions inside.
fn merge_same_blocks(
    cx: &Context,
    body: &mut Body,
    listener: &mut dyn Listener,
    region: RegionId,
) -> bool {
    let mut open = vec![region];
    let mut changed = false;
    while let Some(region) = open.pop() {
        while merge_in_region(cx, body, listener, region) {
            changed = true;
        }
        open.extend(regions_in(body, body.region_blocks(region)));
    }
    changed
}

fn merge_in_region(
    cx: &Context,
    body: &mut Body,
    listener: &mut dyn Listener,
    region: RegionId,
) -> bool {
    // Only blocks that go on to the same ones can do the same.
    let mut groups: Vec<Vec<BlockId>> = Vec::new();
    let mut places = FxHashMap::default();
    for block in body.region_blocks(region).skip(1) {
        let next = body.block_successors(block).to_vec();
        let at = *places.entry(next).or_insert_with(|| {
            groups.push(Vec::new());
            groups.len() - 1
        });
        groups[at].push(block);
    }
    let mut changed = false;
    for group in groups.into_iter().filter(|group| group.len() > 1) {
        for cluster in clusters(body, &jumps_in(body, region), &group) {
            changed |= merge(cx, body, listener, region, &cluster);
        }
    }
    changed
}

fn clusters(body: &Body, jumps: &Jumps, blocks: &[BlockId]) -> Vec<Cluster> {
    let mut found: Vec<Cluster> = Vec::new();
    for &block in blocks {
        let is_simple = body.block_ops(block).all(|op| {
            body.child(op).is_none() && body.regions(op).iter().all(|&r| body.entry(r).is_none())
        });
        let args_stay = body.args(block).iter().all(|&arg| !is_used_elsewhere(body, arg, block));
        if !is_simple || !args_stay {
            continue;
        }
        let hash = hash_of(body, block);
        let fits = found.iter_mut().filter(|cluster| cluster.hash == hash).find_map(|cluster| {
            let differing = compare(body, jumps, cluster.first, block)?;
            Some((cluster, differing))
        });
        match fits {
            Some((cluster, differing)) => {
                cluster.differing.extend(differing);
                cluster.others.push(block);
            }
            None => found.push(Cluster {
                hash,
                first: block,
                others: Vec::new(),
                differing: BTreeSet::new(),
            }),
        }
    }
    found
}

fn is_used_elsewhere(body: &Body, value: ValueId, block: BlockId) -> bool {
    body.uses(value).any(|(user, _)| body.block_of(user) != Some(block))
}

fn hash_of(body: &Body, block: BlockId) -> u64 {
    let mut hasher = FxHasher::default();
    for op in body.block_ops(block) {
        (body.name(op), body.attrs(op), body.properties(op)).hash(&mut hasher);
    }
    hasher.finish()
}

/// The operands that differ between two blocks, if the blocks are the same otherwise.
fn compare(body: &Body, jumps: &Jumps, a: BlockId, b: BlockId) -> Option<Vec<(usize, usize)>> {
    let types = |block| body.args(block).iter().map(|&arg| body.type_of(arg));
    if !types(a).eq(types(b)) || body.block_ops(a).count() != body.block_ops(b).count() {
        return None;
    }
    let args = body.args(a).iter().copied().zip(body.args(b).iter().copied());
    let mut pair =
        Pair { body, jumps, blocks: [a, b], same: args.collect(), differing: Vec::new() };
    let mut ops = body.block_ops(a).zip(body.block_ops(b)).enumerate();
    ops.all(|(number, (x, y))| pair.add(number, x, y)).then_some(pair.differing)
}

/// Two blocks that are being compared.
struct Pair<'a> {
    body: &'a Body,
    jumps: &'a Jumps,
    blocks: [BlockId; 2],
    /// What stands for what inside the blocks.
    same: FxHashMap<ValueId, ValueId>,
    differing: Vec<(usize, usize)>,
}

impl Pair<'_> {
    /// Goes on with an operation of each block. Tells whether the blocks can still be the same.
    fn add(&mut self, number: usize, x: OpId, y: OpId) -> bool {
        let body = self.body;
        let is_used = |op, block| body.results(op).any(|v| is_used_elsewhere(body, v, block));
        let mut operands = body.operands(x).zip(body.operands(y)).enumerate();
        let fits = is_same_kind(body.op(x), body.op(y))
            && operands.all(|(at, values)| self.add_operand((number, at), values.into()))
            && !is_used(x, self.blocks[0])
            && !is_used(y, self.blocks[1]);
        self.same.extend(body.results(x).zip(body.results(y)));
        fits
    }
    fn add_operand(&mut self, place: (usize, usize), values: [ValueId; 2]) -> bool {
        let [p, q] = values;
        if p == q {
            return true;
        }
        let is_inside = |at: usize| self.body.home(values[at]) == Some(self.blocks[at]);
        match [is_inside(0), is_inside(1)] {
            _ if self.body.type_of(p) != self.body.type_of(q) => false,
            [true, true] => self.same.get(&p) == Some(&q),
            [false, false] => {
                self.differing.push(place);
                let can =
                    |at: usize| can_be_passed(self.body, self.jumps, values[at], self.blocks[at]);
                can(0) && can(1)
            }
            _ => false,
        }
    }
}

/// A jump can't pass on what it makes itself.
fn can_be_passed(body: &Body, jumps: &Jumps, value: ValueId, to: BlockId) -> bool {
    let maker = body.maker(value);
    let mut to_it = jumps.get(&to).into_iter().flatten();
    maker.is_none() || !to_it.any(|&(end, _)| Some(end) == maker)
}

/// Makes one block of several.
fn merge(
    cx: &Context,
    body: &mut Body,
    listener: &mut dyn Listener,
    region: RegionId,
    cluster: &Cluster,
) -> bool {
    if cluster.others.is_empty() {
        return false;
    }
    let jumps = jumps_in(body, region);
    if !cluster.differing.is_empty() && !pass_differing(cx, body, listener, cluster, &jumps) {
        return false;
    }
    for block in &cluster.others {
        for &(end, number) in jumps.get(block).into_iter().flatten() {
            body.set_successor(end, number, cluster.first);
        }
        Rewriter::new(cx, body, listener, Place::End(*block)).erase_block(*block);
    }
    true
}

fn pass_more(cx: &Context, body: &mut Body, (end, number): (OpId, usize), more: &[ValueId]) {
    let this = OpRef { body, id: end };
    let old = this.passed_to(cx, number).expect("it was asked before");
    let values: Vec<_> = this.operands_in(old.operands).chain(more.iter().copied()).collect();
    body.set_passed(cx, end, number, &values);
}

/// Has the jumps to several blocks pass on the operands that differ between the blocks. Does nothing
/// if one of them can't.
fn pass_differing(
    cx: &Context,
    body: &mut Body,
    listener: &mut dyn Listener,
    cluster: &Cluster,
    jumps: &Jumps,
) -> bool {
    let all = [&[cluster.first], &cluster.others[..]].concat();
    if !all.iter().all(|&block| can_pass_more(cx, body, jumps, block)) {
        return false;
    }
    let values = differing_values(body, cluster, &all);
    // An operand for which every block gets the same as for an earlier one shares its argument.
    let is_like = |a: usize, b: usize| values.iter().all(|list| list[a] == list[b]);
    let earliest = |at: usize| (0..at).find(|&early| is_like(early, at)).unwrap_or(at);
    let shared: Vec<_> = (0..cluster.differing.len()).map(earliest).collect();
    take_differing(cx, body, listener, cluster, &values[0], &shared);
    for (block, values) in all.iter().zip(&values) {
        let more = values.iter().zip(&shared).enumerate().filter(|(at, (_, first))| at == *first);
        let more: Vec<_> = more.map(|(_, (&value, _))| value).collect();
        for &jump in jumps.get(block).into_iter().flatten() {
            pass_more(cx, body, jump, &more);
        }
    }
    true
}

/// Gives the first block an argument for each operand that differs, unless it shares that of an
/// earlier one, and uses the arguments.
fn take_differing(
    cx: &Context,
    body: &mut Body,
    listener: &mut dyn Listener,
    cluster: &Cluster,
    values: &[ValueId],
    shared: &[usize],
) {
    let ops: Vec<_> = body.block_ops(cluster.first).collect();
    let mut args = Vec::new();
    for (at, &(op, operand)) in cluster.differing.iter().enumerate() {
        let arg = args.get(shared[at]).copied().unwrap_or_else(|| {
            let (ty, loc) = (body.type_of(values[at]), loc_of(body, values[at]));
            body.add_arg(cluster.first, ty, loc)
        });
        args.push(arg);
        let mut rewriter = Rewriter::new(cx, body, listener, Place::End(cluster.first));
        rewriter.modify(ops[op], |body| body.set_operand(ops[op], operand, arg));
    }
}

/// The operands of each block that differ.
fn differing_values(body: &Body, cluster: &Cluster, blocks: &[BlockId]) -> Vec<Vec<ValueId>> {
    let of = |&block: &BlockId| {
        let ops: Vec<_> = body.block_ops(block).collect();
        cluster.differing.iter().map(|&(op, at)| body.operand(ops[op], at)).collect()
    };
    blocks.iter().map(of).collect()
}

fn loc_of(body: &Body, value: ValueId) -> Loc {
    match body.source(value) {
        Source::Op(maker) => body.loc(maker),
        Source::Block(block) => body.arg_loc(block, body.index(value)),
    }
}

/// Uses a value itself instead of an argument that is always this value, also in the regions inside.
fn drop_same_args(
    cx: &Context,
    body: &mut Body,
    listener: &mut dyn Listener,
    region: RegionId,
) -> bool {
    let mut open = vec![region];
    let mut changed = false;
    while let Some(region) = open.pop() {
        for (block, jumps) in jumps_in_order(body, region) {
            let args = (0..body.args(block).len()).rev();
            args.for_each(|at| changed |= drop_same_arg(cx, body, listener, (block, at), &jumps));
        }
        open.extend(regions_in(body, body.region_blocks(region)));
    }
    changed
}

/// The blocks of a region that something jumps to, with these jumps.
fn jumps_in_order(body: &Body, region: RegionId) -> Vec<(BlockId, Vec<(OpId, usize)>)> {
    let mut jumps = jumps_in(body, region);
    let blocks = body.region_blocks(region);
    blocks.filter_map(|block| Some((block, jumps.remove(&block)?))).collect()
}

fn drop_same_arg(
    cx: &Context,
    body: &mut Body,
    listener: &mut dyn Listener,
    (block, at): (BlockId, usize),
    jumps: &[(OpId, usize)],
) -> bool {
    let arg = body.args(block)[at];
    let Some(value) = always_passed(cx, body, jumps, at).filter(|&value| value != arg) else {
        return false;
    };
    Rewriter::new(cx, body, listener, Place::End(block)).replace_uses(arg, value);
    body.erase_arg(block, at);
    jumps.iter().for_each(|&jump| stop_passing(cx, body, jump, at));
    true
}

/// The value that every jump passes for the argument with this number, if it is one value.
fn always_passed(cx: &Context, body: &Body, jumps: &[(OpId, usize)], at: usize) -> Option<ValueId> {
    let value = |&(end, number): &(OpId, usize)| {
        let this = OpRef { body, id: end };
        let passed = this.passed_to(cx, number)?;
        this.operands_in(passed.operands).nth(at.checked_sub(passed.made)?)
    };
    let first = value(jumps.first()?)?;
    jumps.iter().all(|jump| value(jump) == Some(first)).then_some(first)
}

fn stop_passing(cx: &Context, body: &mut Body, (end, number): (OpId, usize), at: usize) {
    let this = OpRef { body, id: end };
    let passed = this.passed_to(cx, number).expect("it was asked before");
    let at = at - passed.made;
    let others = this.operands_in(passed.operands).enumerate().filter(|&(index, _)| index != at);
    let others: Vec<_> = others.map(|(_, value)| value).collect();
    body.set_passed(cx, end, number, &others);
}
