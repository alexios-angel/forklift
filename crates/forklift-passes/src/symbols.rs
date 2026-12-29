//! Passes about symbols: `symbol-dce` and `symbol-privatize`.
//!
//! They follow `mlir/lib/Transforms/{SymbolDCE,SymbolPrivatize}.cpp` of LLVM 23.1.4.

use forklift_ir::Context;
use forklift_ir::body::{Body, OpId, OpRef};
use forklift_ir::symbol::{
    SymbolTable, is_symbol, is_table, ops_directly_in, symbol_name, symbol_uses, visibility,
};
use rustc_hash::{FxHashMap, FxHashSet};

use crate::options::{Kind, OptionDef};
use crate::pass::{Failed, Job, Pass};

/// `symbol-dce`
pub fn erase_unused() -> Pass {
    Pass::new("symbol-dce", "Eliminate dead symbols", run_erase_unused)
        .titled("SymbolDCEPass")
        .counting(&[("num-dce'd", "Number of symbols DCE'd")])
}

fn run_erase_unused(job: &mut Job<'_>) -> Result<(), Failed> {
    let top = job.target();
    if !is_table(job.cx, top) {
        let message = "was scheduled to run under SymbolDCE, but does not define a symbol table";
        return Err(job.fail(top.op_error(job.cx, message)));
    }
    // Something outside can only use the symbols if it can use the operation itself.
    let is_hidden =
        !job.is_inside || !is_symbol(job.cx, top) || visibility(job.cx, top) == "private";
    let mut search =
        Search { cx: job.cx, tables: FxHashMap::default(), live: FxHashSet::default() };
    let mut found = Vec::new();
    match search.table(top, is_hidden) {
        Ok(()) => search.unused(top, &mut Vec::new(), &mut found),
        Err(unclear) => {
            let message = "operation contains potentially unknown symbol table, meaning that we \
                           can't reliable compute symbol uses";
            return Err(job.fail(unclear.error(job.cx, message)));
        }
    }
    job.count(0, found.len());
    for (path, op) in found {
        let mut body = &mut *job.body;
        for stub in path {
            body = body.child_mut(stub).expect("the search went through it");
        }
        body.erase(op);
    }
    Ok(())
}

/// Says which operation it is, among those of all bodies.
type Key = (*const Body, OpId);

fn key(op: OpRef<'_>) -> Key {
    (std::ptr::from_ref(op.body), op.id)
}

/// Finds the symbols that something needs.
struct Search<'a> {
    cx: &'a Context,
    tables: FxHashMap<Key, SymbolTable<'a>>,
    live: FxHashSet<Key>,
}

/// An operation, and the one around it.
type Inside<'a> = (OpRef<'a>, OpRef<'a>);

impl<'a> Search<'a> {
    /// Looks at the operations in a table. If nothing outside can use its names, `is_hidden` is set.
    ///
    /// # Errors
    /// Gives an operation of which nobody knows what it uses.
    fn table(&mut self, table: OpRef<'a>, is_hidden: bool) -> Result<(), OpRef<'a>> {
        let mut open: Vec<Inside<'a>> = Vec::new();
        for op in ops_directly_in(table).map(|op| table.body.op(op)) {
            let is_needed = !is_symbol(self.cx, op) || !self.can_go(op, is_hidden);
            if is_needed && self.live.insert(key(op)) {
                open.push((op, table));
            }
        }
        while let Some((op, around)) = open.pop() {
            if is_table(self.cx, op) {
                // The names in it are hidden too if nobody outside can name the table.
                let is_unseen =
                    is_hidden || !is_symbol(self.cx, op) || visibility(self.cx, op) == "private";
                self.table(op, is_unseen)?;
            } else {
                let inside = ops_directly_in(op).map(|inner| op.body.op(inner));
                open.extend(inside.filter(|inner| !inner.regions().is_empty()).map(|i| (i, op)));
            }
            if is_table(self.cx, around) {
                self.uses(op, around, &mut open)?;
            }
        }
        Ok(())
    }
    fn can_go(&self, op: OpRef<'_>, is_hidden: bool) -> bool {
        let visibility = visibility(self.cx, op);
        // A nested symbol can be used by all that can name the table around it.
        visibility == "private" || visibility == "nested" && is_hidden
    }
    /// Marks all that an operation refers to.
    fn uses(
        &mut self,
        op: OpRef<'a>,
        around: OpRef<'a>,
        open: &mut Vec<Inside<'a>>,
    ) -> Result<(), OpRef<'a>> {
        let cx = self.cx;
        let table = self.tables.entry(key(around)).or_insert_with(|| SymbolTable::new(cx, around));
        for (_, reference) in symbol_uses(cx, op).ok_or(op)? {
            let path = table.find_path(cx, reference).unwrap_or_default();
            // Each part of the path is around the next one.
            let outer = std::iter::once(around).chain(path.iter().copied());
            let live = &mut self.live;
            open.extend(
                path.iter().copied().zip(outer).filter(|(found, _)| live.insert(key(*found))),
            );
        }
        Ok(())
    }
    /// Collects the symbols that nothing needs, each with the bodies on the way to it.
    fn unused(&self, at: OpRef<'_>, path: &mut Vec<OpId>, found: &mut Vec<(Vec<OpId>, OpId)>) {
        for id in ops_directly_in(at) {
            let op = at.body.op(id);
            if is_table(self.cx, at) && is_symbol(self.cx, op) && !self.live.contains(&key(op)) {
                found.push((path.clone(), id));
                continue;
            }
            let has_body = at.body.child(id).is_some();
            path.extend(has_body.then_some(id));
            self.unused(op, path, found);
            path.truncate(path.len() - usize::from(has_body));
        }
    }
}

/// `symbol-privatize`
pub fn make_private() -> Pass {
    let exclude = OptionDef::list(
        "exclude",
        Kind::Text,
        "Comma separated list of symbols that should not be marked private",
    );
    Pass::with_options("symbol-privatize", "Mark symbols private", [exclude], |setup| {
        let kept = setup.options.texts("exclude").to_vec();
        Ok(Box::new(move |job| {
            run_make_private(job, &kept);
            Ok(())
        }))
    })
    .titled("SymbolPrivatizePass")
}

fn run_make_private(job: &mut Job<'_>, kept: &[String]) {
    let cx = job.cx;
    let is_chosen = |op: OpRef<'_>| {
        let name = symbol_name(cx, op).map(|name| cx.text(name));
        is_symbol(cx, op) && !kept.iter().any(|kept| Some(kept.as_str()) == name)
    };
    let target = job.target();
    let chosen = ops_directly_in(target).filter(|&op| is_chosen(target.body.op(op)));
    for op in chosen.collect::<Vec<_>>() {
        job.body.set_attr(cx, op, "sym_visibility", cx.string("private"));
    }
}
