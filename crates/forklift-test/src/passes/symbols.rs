//! Passes that look for symbols: `mlir/test/lib/IR/TestSymbolUses.cpp`.

use forklift_func::FuncOp;
use forklift_ir::Context;
use forklift_ir::body::{OpId, OpRef};
use forklift_ir::data::{Attr, Str};
use forklift_ir::function::is_external;
use forklift_ir::location::{Diagnostic, Severity};
use forklift_ir::symbol::{
    SymbolTable, is_symbol, is_table, ops_directly_in, rename, symbol_name, symbol_uses,
};
use forklift_passes::pass::{Failed, Job, Pass};

pub fn passes() -> Vec<Pass> {
    vec![
        Pass::new("test-symbol-uses", "Test detection of symbol uses", show_uses)
            .only_on("builtin.module"),
        Pass::new("test-symbol-rauw", "Test replacement of symbol uses", |job| {
            let mut renamed = Vec::new();
            if uses_in_table(job.cx, job.target()).is_some() {
                new_names(job.cx, job.target(), &mut Vec::new(), &mut renamed);
            }
            for (path, name) in renamed {
                rename(job.cx, job.body, job.op, &path, &name);
            }
            Ok(())
        })
        .only_on("builtin.module"),
    ]
}

/// The uses in an operation with names of its own, but for its own attributes.
fn uses_in_table<'a>(cx: &Context, table: OpRef<'a>) -> Option<Vec<(OpRef<'a>, Attr)>> {
    let mut found = Vec::new();
    for op in ops_directly_in(table) {
        found.extend(symbol_uses(cx, table.body.op(op))?);
    }
    Some(found)
}

/// Finds the symbols that will be called something else. Those inside come first.
fn new_names(
    cx: &Context,
    table: OpRef<'_>,
    path: &mut Vec<Str>,
    found: &mut Vec<(Vec<Str>, String)>,
) {
    for op in ops_directly_in(table).map(|op| table.body.op(op)) {
        let Some(name) = symbol_name(cx, op) else { continue };
        path.push(name);
        if is_table(cx, op) {
            new_names(cx, op, path, found);
        }
        let new = op.attr(cx, "sym.new_name").and_then(|name| cx.as_str(name));
        found.extend(new.map(|new| (path.clone(), new.to_owned())));
        path.pop();
    }
}

/// The tables around a symbol, from the outside in, each with the name that leads on from there.
type Path<'a> = Vec<(OpRef<'a>, Str)>;

struct Uses<'a> {
    cx: &'a Context,
    /// The module.
    top: OpRef<'a>,
    said: Vec<Diagnostic>,
    /// Functions without a body that nothing uses.
    dead: Vec<(OpId, String)>,
}

fn show_uses(job: &mut Job<'_>) -> Result<(), Failed> {
    let (cx, top) = (job.cx, job.target());
    let mut uses = Uses { cx, top, said: Vec::new(), dead: Vec::new() };
    // An unknown operation ends the search.
    let _ = uses.inside(top, &mut Vec::new());
    let Uses { said, dead, .. } = uses;
    said.into_iter().for_each(|message| job.say(Box::new(message)));
    for (op, name) in dead {
        job.body.erase(op);
        let loc = job.target().loc();
        let text = format!("{name} function successfully erased");
        job.say(Diagnostic::new(Severity::Remark, loc, text));
    }
    Ok(())
}

impl<'a> Uses<'a> {
    fn remark(&mut self, op: OpRef<'_>, text: String) {
        self.said.push(*Diagnostic::new(Severity::Remark, op.loc(), text));
    }
    /// Looks at all symbols in an operation, those deeper inside first.
    fn inside(&mut self, table: OpRef<'a>, path: &mut Path<'a>) -> Option<()> {
        for id in ops_directly_in(table) {
            let op = table.body.op(id);
            let name = symbol_name(self.cx, op);
            path.extend(name.map(|name| (table, name)));
            if name.is_none() && is_table(self.cx, op) {
                // No name leads into it from outside.
                self.inside(op, &mut Vec::new())?;
                continue;
            }
            self.inside(op, path)?;
            if is_symbol(self.cx, op) {
                self.symbol(id, op, path)?;
            }
            path.truncate(path.len() - usize::from(name.is_some()));
        }
        Some(())
    }
    fn symbol(&mut self, id: OpId, op: OpRef<'a>, path: &Path<'a>) -> Option<()> {
        let Some(inside) = symbol_uses(self.cx, op) else {
            let text = "symbol contains an unknown nested operation that 'may' define a new symbol \
                        table";
            self.remark(op, text.to_owned());
            return None;
        };
        if !inside.is_empty() {
            self.remark(op, format!("symbol contains {} nested references", inside.len()));
        }
        let uses = self.uses_of(path)?;
        if uses.is_empty() {
            let table = path.last()?.0;
            let is_outer = std::ptr::eq(table.body, self.top.body) && table.id == self.top.id;
            if FuncOp::view(self.cx, op).is_some() && is_external(op) && is_outer {
                self.dead.push((id, self.cx.text(path.last()?.1).to_owned()));
            }
            self.remark(op, "symbol has no uses".to_owned());
            return Some(());
        }
        let name = op.attr(self.cx, "sym_name").map(|name| self.cx.show_attr(name))?;
        for &(user, reference, table) in &uses {
            let is_found = SymbolTable::new(self.cx, table).find(self.cx, reference).is_some();
            let text = if is_found { "found use" } else { "failed to resolve use" };
            let reference = self.cx.show_attr(reference);
            self.remark(user, format!("{text} of symbol : {reference} : {name}"));
        }
        self.remark(op, format!("symbol has {} uses", uses.len()));
        Some(())
    }
    /// All uses of a symbol, each with the table whose names it uses.
    fn uses_of(&self, path: &Path<'a>) -> Option<Vec<(OpRef<'a>, Attr, OpRef<'a>)>> {
        let mut found = Vec::new();
        for at in 0..path.len() {
            let names: Vec<_> = path[at..].iter().map(|&(_, name)| name).collect();
            let is_it = |reference: Attr| {
                let Some((root, nested)) = self.cx.as_symbol(reference) else { return false };
                root == names[0] && nested.starts_with(&names[1..])
            };
            let uses = uses_in_table(self.cx, path[at].0)?.into_iter();
            let uses = uses.filter(|&(_, reference)| is_it(reference));
            found.extend(uses.map(|(user, reference)| (user, reference, path[at].0)));
        }
        Some(found)
    }
}
