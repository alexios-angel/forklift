//! Checks that a module is well formed.
//!
//! The checks, their order and their messages follow `mlir/lib/IR/Verifier.cpp` of LLVM 23.1.4.

use crate::body::{BlockId, Body, OpId, OpRef, RegionId, Source, ValueId};
use crate::context::Context;
use crate::data::{Attr, Str, Type};
use crate::declare::check::check_traits;
use crate::dialect::{AttrPlace, Trait};
use crate::dominance::Dominance;
use crate::interfaces;
use crate::location::{Checked, Diagnostic};
use crate::symbol;
use std::iter;

/// Checks an operation and all in it.
///
/// # Errors
/// The first thing that is wrong. Operations that are isolated from each other are checked apart, so
/// there can be one for each.
pub fn verify(cx: &Context, op: OpRef<'_>) -> Checked {
    verify_in(cx, op, op.parent().as_slice())
}

/// Whether [`verify`] finds nothing wrong. What the checks have to say beside that isn't kept.
pub(crate) fn is_right(cx: &Context, op: OpRef<'_>) -> bool {
    let said = cx.take_remarks();
    let is_right = verify(cx, op).is_ok();
    drop(cx.take_remarks());
    said.into_iter().for_each(|remark| cx.remark(remark));
    is_right
}

/// Checks an operation and all in it when the ones around it can be in other bodies. `around` has the
/// nearest one in each of these bodies, from the inside out.
///
/// # Errors
/// As for [`verify`].
pub fn verify_in(cx: &Context, op: OpRef<'_>, around: &[OpRef<'_>]) -> Checked {
    Verifier { cx, body: op.body, start: op.id, around, all: true }.whole(op)
}

/// Like [`verify_in`], but without the isolated operations inside.
///
/// # Errors
/// As for [`verify`].
pub fn verify_level(cx: &Context, op: OpRef<'_>, around: &[OpRef<'_>]) -> Checked {
    Verifier { cx, body: op.body, start: op.id, around, all: false }.whole(op)
}

/// Checks an operation, but not what is in it, nor what can only be known from that.
///
/// # Errors
/// What is wrong with it.
pub fn verify_alone(cx: &Context, op: OpRef<'_>, around: &[OpRef<'_>]) -> Checked {
    Verifier { cx, body: op.body, start: op.id, around, all: true }.op_alone(op.id)
}

/// Has the dialect that an attribute's name begins with check it.
pub(crate) fn check_named(
    cx: &Context,
    op: OpRef<'_>,
    place: AttrPlace,
    attr: (Str, Attr),
) -> Checked {
    let Some((dialect, _)) = cx.text(attr.0).split_once('.') else { return Ok(()) };
    let check = cx.dialect(dialect).and_then(|dialect| dialect.check_attr);
    check.map_or(Ok(()), |check| check(cx, op, place, attr))
}

struct Verifier<'a> {
    cx: &'a Context,
    body: &'a Body,
    /// Where the check began, and the nearest operation around it in each body.
    start: OpId,
    around: &'a [OpRef<'a>],
    /// Whether isolated operations inside are checked too.
    all: bool,
}

impl<'a> Verifier<'a> {
    fn whole(&self, op: OpRef<'_>) -> Checked {
        self.op(op.id)?;
        if op.regions().is_empty() {
            return Ok(());
        }
        self.dominance(op.id, &Dominance::new(op.body, op.id))
    }
    fn at(&self, op: OpId) -> OpRef<'a> {
        OpRef { body: self.body, id: op }
    }
    /// The operations around another, from the inside out.
    fn around(&self, op: OpId) -> impl Iterator<Item = OpRef<'a>> + Clone {
        let here = if op == self.start { None } else { self.at(op).parent() };
        let nearest = here.into_iter().chain(self.around.iter().copied());
        nearest.flat_map(|op| iter::successors(Some(op), |op| op.parent()))
    }
    /// Whether a trait holds, or may hold because the operation isn't known.
    fn might_have(&self, op: OpId, what: Trait) -> bool {
        self.at(op).def(self.cx).is_none_or(|def| def.has(what))
    }
    fn is_isolated(&self, op: OpId) -> bool {
        self.at(op).def(self.cx).is_some_and(|def| def.has(Trait::IsolatedFromAbove))
    }
    /// Whether the operation is checked apart from what is around it.
    fn is_apart(&self, op: OpId) -> bool {
        !self.body.op(op).regions().is_empty() && self.is_isolated(op)
    }

    fn op(&self, op: OpId) -> Checked {
        self.op_alone(op)?;
        self.tokens(op)?;
        for (number, &region) in self.body.regions(op).iter().enumerate() {
            self.region_shape(op, number, region)?;
        }
        for &region in self.body.regions(op) {
            for block in self.body.region_blocks(region) {
                self.block(op, region, block)?;
            }
        }
        if self.all {
            self.isolated_ops(op)?;
        }
        if self.at(op).def(self.cx).is_some() { self.op_whole(op) } else { self.unregistered(op) }
    }
    /// Checks what doesn't depend on the operations inside.
    fn op_alone(&self, op: OpId) -> Checked {
        let (cx, here, mut around) = (self.cx, self.at(op), self.around(op));
        for &attr in cx.entries(self.body.attrs(op)) {
            check_named(cx, here, AttrPlace::Operation, attr)?;
        }
        let Some(def) = here.def(cx) else { return Ok(()) };
        match &def.shape {
            Some(shape) => {
                shape.check(cx, here, &around)?;
                shape.check_rest(cx, here)?;
            }
            None => check_traits(cx, here, &def.traits)?,
        }
        symbol::check_symbol(cx, here, around.next())?;
        interfaces::check(cx, here)?;
        def.verify.as_ref().map_or(Ok(()), |verify| verify(cx, here))
    }
    /// Checks what can only be known once all inside is right.
    fn op_whole(&self, op: OpId) -> Checked {
        let (cx, here) = (self.cx, self.at(op));
        let Some(def) = here.def(cx) else { return Ok(()) };
        if let Some(shape) = &def.shape {
            shape.check_ends(cx, here)?;
        }
        if self.is_isolated(op) {
            self.isolation(op)?;
        }
        if def.has(Trait::SymbolTable) {
            symbol::check_table(cx, here)?;
        }
        interfaces::check_whole(cx, here)?;
        def.verify_regions.as_ref().map_or(Ok(()), |verify| verify(cx, here))
    }
    fn region_shape(&self, op: OpId, number: usize, region: RegionId) -> Checked {
        let (cx, body, here) = (self.cx, self.body, self.at(op));
        let Some(entry) = body.entry(region) else { return Ok(()) };
        let is_graph = here.def(cx).is_some_and(|def| def.has(Trait::GraphRegion));
        if is_graph && body.single_block(region).is_none() {
            let message = format!("expects graph region #{number} to have 0 or 1 blocks");
            return Err(here.op_error(cx, &message));
        }
        if body.predecessors(region).get(&entry).is_some_and(|before| !before.is_empty()) {
            let message = "entry block of region may not have predecessors";
            return Err(Diagnostic::error(here.loc(), message));
        }
        Ok(())
    }
    fn block(&self, op: OpId, region: RegionId, block: BlockId) -> Checked {
        self.block_start(op, region, block)?;
        for inner in self.body.block_ops(block).filter(|&inner| !self.is_apart(inner)) {
            if self.body.child(inner).is_some() { self.apart(op, inner)? } else { self.op(inner)? }
        }
        self.block_end(op, region, block)
    }
    /// Whether an operation without a declaration may be there.
    fn unregistered(&self, op: OpId) -> Checked {
        let (cx, here) = (self.cx, self.at(op));
        let name = cx.op_name(here.name());
        match cx.op_dialect(here.name()) {
            None if cx.allows_unregistered() => Ok(()),
            None => Err(here.op_error(
                cx,
                "created with unregistered dialect. If this is intended, please call \
                 allowUnregisteredDialects() on the MLIRContext, or use \
                 -allow-unregistered-dialect with the MLIR opt tool used",
            )),
            Some(dialect) if dialect.allows_unknown => Ok(()),
            Some(dialect) => {
                let message = format!(
                    "unregistered operation '{name}' found in dialect ('{}') that does not allow \
                     unknown operations",
                    dialect.name
                );
                Err(here.error(cx, &message))
            }
        }
    }
    /// Checks the isolated operations directly inside. The errors of all of them are given.
    fn isolated_ops(&self, op: OpId) -> Checked {
        let body = self.body;
        let mut failure: Option<Box<Diagnostic>> = None;
        let blocks = body.regions(op).iter().flat_map(|&region| body.region_blocks(region));
        for inner in blocks.flat_map(|block| body.block_ops(block)) {
            if !self.is_apart(inner) {
                continue;
            }
            let Err(error) = self.apart(op, inner) else { continue };
            match &mut failure {
                Some(first) => first.more.push(*error),
                None => failure = Some(error),
            }
        }
        failure.map_or(Ok(()), Err)
    }

    fn apart(&self, around: OpId, op: OpId) -> Checked {
        let around: Vec<_> =
            iter::once(self.at(around)).chain(self.around.iter().copied()).collect();
        // `Body::op` looks through a stub to the body of the operation.
        verify_in(self.cx, self.body.op(op), &around)
    }

    fn block_start(&self, op: OpId, region: RegionId, block: BlockId) -> Checked {
        let (cx, body) = (self.cx, self.body);
        if body.entry(region) != Some(block) {
            let token = body.args(block).iter().position(|&arg| body.type_of(arg) == Type::TOKEN);
            if let Some(number) = token {
                let message = format!(
                    "token block argument #{number} is only allowed in a region entry block"
                );
                return Err(Diagnostic::error(body.arg_loc(block, number), message));
            }
        }
        let Some(last) = body.last_op(block) else {
            if self.needs_no_terminator(op, region) {
                return Ok(());
            }
            let message = "empty block: expect at least a terminator";
            return Err(Diagnostic::error(body.loc(op), message));
        };
        match body.block_ops(block).find(|&o| o != last && !body.successors(o).is_empty()) {
            None => Ok(()),
            Some(op) => {
                let message = "operation with block successors must terminate its parent block";
                Err(self.at(op).error(cx, message))
            }
        }
    }
    fn block_end(&self, op: OpId, region: RegionId, block: BlockId) -> Checked {
        let (cx, body) = (self.cx, self.body);
        let Some(last) = body.last_op(block) else { return Ok(()) };
        if body.block_successors(block).iter().any(|&to| body.region_of(to) != Some(region)) {
            let message = "branching to block of a different region";
            return Err(self.at(last).op_error(cx, message));
        }
        if self.needs_no_terminator(op, region) || self.might_have(last, Trait::Terminator) {
            return Ok(());
        }
        let shown = body.op(last).show(cx);
        let message = format!("block with no terminator, has {shown}");
        Err(self.at(last).error(cx, &message))
    }
    fn needs_no_terminator(&self, op: OpId, region: RegionId) -> bool {
        self.body.single_block(region).is_some() && self.might_have(op, Trait::NoTerminator)
    }

    fn tokens(&self, op: OpId) -> Checked {
        let (cx, body, here) = (self.cx, self.body, self.at(op));
        let is_token = |value: ValueId| body.type_of(value) == Type::TOKEN;
        for (number, value) in here.results().enumerate().filter(|&(_, value)| is_token(value)) {
            if !self.might_have(op, Trait::TokenProducer) {
                let message = format!(
                    "produces token result #{number} but does not have the TokenProducerTrait"
                );
                return Err(here.op_error(cx, &message));
            }
            self.token_users(value)?;
        }
        for entry in body.regions(op).iter().filter_map(|&region| body.entry(region)) {
            self.token_args(op, entry)?;
        }
        Ok(())
    }
    fn token_args(&self, op: OpId, entry: BlockId) -> Checked {
        let body = self.body;
        for (number, &value) in body.args(entry).iter().enumerate() {
            if body.type_of(value) != Type::TOKEN {
                continue;
            }
            if !self.might_have(op, Trait::TokenProducer) {
                let message = format!(
                    "token entry block argument #{number} requires the parent operation to have \
                     the TokenProducerTrait"
                );
                return Err(Diagnostic::error(body.arg_loc(entry, number), message));
            }
            self.token_users(value)?;
        }
        Ok(())
    }
    fn token_users(&self, value: ValueId) -> Checked {
        let mut uses = self.body.uses(value);
        let Some((user, number)) = uses.find(|use_| !self.might_have(use_.0, Trait::TokenConsumer))
        else {
            return Ok(());
        };
        let message =
            format!("consumes token operand #{number} but does not have the TokenConsumerTrait");
        Err(self.at(user).op_error(self.cx, &message))
    }

    /// Checks that nothing in an isolated operation uses a value from around it.
    fn isolation(&self, op: OpId) -> Checked {
        for &outer in self.body.regions(op) {
            let mut regions = vec![outer];
            while let Some(region) = regions.pop() {
                self.isolated_region(op, outer, region, &mut regions)?;
            }
        }
        Ok(())
    }
    fn isolated_region(
        &self,
        op: OpId,
        outer: RegionId,
        region: RegionId,
        more: &mut Vec<RegionId>,
    ) -> Checked {
        let body = self.body;
        for inner in body.region_blocks(region).flat_map(|block| body.block_ops(block)) {
            let outside = body.operands(inner).find(|&value| !self.is_inside(outer, value));
            if let Some(value) = outside {
                return Err(self.not_isolated(op, inner, value));
            }
            if !self.is_isolated(inner) {
                more.extend(body.regions(inner));
            }
        }
        Ok(())
    }
    /// What is wrong with an operand that comes from around the isolated operation, or from an
    /// operation that is in no block.
    fn not_isolated(&self, isolated: OpId, user: OpId, value: ValueId) -> Box<Diagnostic> {
        let user = self.at(user);
        if self.body.home(value).is_none() {
            return user.error(self.cx, "operation's operand is unlinked");
        }
        let error = user.op_error(self.cx, "using value defined outside the region");
        error.note(self.body.loc(isolated), "required by region isolation constraints")
    }
    fn is_inside(&self, region: RegionId, value: ValueId) -> bool {
        let home = self.body.home(value).and_then(|block| self.body.region_of(block));
        self.is_around(region, home)
    }
    /// Whether `outer` is `inner` or a region around it.
    fn is_around(&self, outer: RegionId, mut inner: Option<RegionId>) -> bool {
        while let Some(region) = inner {
            if region == outer {
                return true;
            }
            inner = self.body.outer_region(region);
        }
        false
    }

    /// Checks that values are made before they are used.
    fn dominance(&self, op: OpId, dominance: &Dominance) -> Checked {
        let body = self.body;
        let mut waiting = vec![op];
        while let Some(op) = waiting.pop() {
            for block in body.regions(op).iter().flat_map(|&region| body.region_blocks(region)) {
                self.block_dominance(block, dominance)?;
                waiting.extend(body.block_ops(block).filter(|&inner| self.is_part(inner)));
            }
        }
        Ok(())
    }
    /// Whether the operation has regions that are checked together with what is around it.
    fn is_part(&self, op: OpId) -> bool {
        !self.body.op(op).regions().is_empty() && !self.is_isolated(op)
    }
    fn block_dominance(&self, block: BlockId, dominance: &Dominance) -> Checked {
        let body = self.body;
        if !dominance.is_reachable(body, block) {
            return Ok(());
        }
        for op in body.block_ops(block) {
            let reaches =
                |value| self.is_loose(value) || dominance.value_reaches(self.cx, body, value, op);
            if let Some(number) = body.operands(op).position(|value| !reaches(value)) {
                return Err(self.not_dominated(op, number));
            }
        }
        Ok(())
    }
    /// Whether a value comes from something that is in no region yet. It has no place to compare then.
    /// In a module or function that is an error all the same, because it is a value from outside.
    fn is_loose(&self, value: ValueId) -> bool {
        self.body.home(value).and_then(|block| self.body.region_of(block)).is_none()
    }
    fn not_dominated(&self, op: OpId, number: usize) -> Box<Diagnostic> {
        let body = self.body;
        let error = format!("operand #{number} does not dominate this use");
        let error = self.at(op).error(self.cx, &error);
        let value = body.operand(op, number);
        let place = self.place_seen_from(op, body.home(value));
        match body.source(value) {
            Source::Op(maker) => {
                let place = match place {
                    _ if body.block_of(op) == body.block_of(maker) => "in the same block".into(),
                    "neither in a parent nor in a child region" => format!("is {place}"),
                    _ => place.to_owned(),
                };
                error.note(body.loc(maker), format!("operand defined here (op {place})"))
            }
            Source::Block(block) => {
                let Some(region) = body.region_of(block) else { return error };
                let index = body.region_blocks(region).take_while(|&other| other != block).count();
                let note = format!("operand defined as a block argument (block #{index} {place})");
                match body.owner(region) {
                    Some(owner) => error.note(body.loc(owner), note),
                    None => error,
                }
            }
        }
    }
    /// How the region of a block lies to that of an operation.
    fn place_seen_from(&self, op: OpId, home: Option<BlockId>) -> &'static str {
        let region_of = |block: Option<BlockId>| block.and_then(|b| self.body.region_of(b));
        let (region, defined_in) = (region_of(self.body.block_of(op)), region_of(home));
        if region == defined_in {
            "in the same region"
        } else if defined_in.is_some_and(|outer| self.is_around(outer, region)) {
            "in a parent region"
        } else if region.is_some_and(|outer| self.is_around(outer, defined_in)) {
            "in a child region"
        } else {
            "neither in a parent nor in a child region"
        }
    }
}
