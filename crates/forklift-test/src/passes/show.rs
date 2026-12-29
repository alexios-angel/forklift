//! Passes that show what is in a module: `mlir/test/lib/IR/TestPrint*.cpp`.

use std::fmt::Write as _;

use forklift_ir::Context;
use forklift_ir::body::{BlockId, Body, OpRef, Place, RegionId, Source, ValueId};
use forklift_ir::data::Str;
use forklift_ir::location::Loc;
use forklift_ir::text::print_op;
use forklift_passes::pass::{Failed, Job, Pass};

use super::walk;

pub fn passes() -> Vec<Pass> {
    let read = |name: &str, show: fn(&Context, OpRef<'_>, &mut String)| {
        Pass::new(name, "Shows what is in the module", move |job| {
            let mut out = String::new();
            show(job.cx, job.target(), &mut out);
            job.print(out);
            Ok(())
        })
    };
    let uses = read("test-print-defuse", |cx, op, out| walk(op, &mut |op| show_uses(cx, op, out)));
    let nesting = read("test-print-nesting", |cx, op, out| Nesting { cx, out, depth: 0 }.op(op));
    let invalid = "Shows an operation that isn't right, and one that is";
    vec![uses, nesting, Pass::new("test-print-invalid", invalid, show_invalid)]
}

fn show_uses(cx: &Context, op: OpRef<'_>, out: &mut String) {
    let (name, count) = (cx.op_name(op.name()), op.operands().len());
    let _ = writeln!(out, "Visiting op '{name}' with {count} operands:");
    for operand in op.operands() {
        let _ = match op.body.source(operand) {
            Source::Op(maker) => {
                let maker = cx.op_name(op.body.name(maker));
                writeln!(out, "  - Operand produced by operation '{maker}'")
            }
            Source::Block(_) => {
                let number = op.body.index(operand);
                writeln!(out, "  - Operand produced by Block argument, number {number}")
            }
        };
    }
    let _ = writeln!(out, "Has {} results:", op.results().len());
    for (index, result) in op.results().enumerate() {
        let _ = write!(out, "  - Result {index}");
        show_users(cx, op.body, result, out);
    }
}

fn show_users(cx: &Context, body: &Body, value: ValueId, out: &mut String) {
    let count = body.uses(value).count();
    let _ = match count {
        0 => writeln!(out, " has no uses"),
        1 => write!(out, " has a single use: "),
        _ => writeln!(out, " has {count} uses:"),
    };
    for (user, _) in body.uses(value) {
        let _ = writeln!(out, "    - {}", cx.op_name(body.name(user)));
    }
}

struct Nesting<'a> {
    cx: &'a Context,
    out: &'a mut String,
    depth: usize,
}

impl Nesting<'_> {
    fn line(&mut self, text: &str) {
        let _ = writeln!(self.out, "{}{text}", "  ".repeat(self.depth));
    }
    fn deeper(&mut self, show: impl FnOnce(&mut Self)) {
        self.depth += 1;
        show(self);
        self.depth -= 1;
    }
    fn op(&mut self, op: OpRef<'_>) {
        let (name, operands) = (self.cx.op_name(op.name()), op.operands().len());
        let results = op.results().len();
        self.line(&format!("visiting op: '{name}' with {operands} operands and {results} results"));
        let mut attrs: Vec<(Str, _)> = op.all_attrs(self.cx);
        attrs.sort_by_key(|&(name, _)| self.cx.text(name));
        if !attrs.is_empty() {
            self.line(&format!("{} attributes:", attrs.len()));
        }
        for (name, value) in attrs {
            let value = self.cx.show_attr(value);
            self.line(&format!(" - '{}' : '{value}'", self.cx.text(name)));
        }
        self.line(&format!(" {} nested regions:", op.regions().len()));
        self.deeper(|this| {
            op.regions().iter().for_each(|&region| this.region(op.body, region));
        });
    }
    fn region(&mut self, body: &Body, region: RegionId) {
        self.line(&format!("Region with {} blocks:", body.region_blocks(region).count()));
        self.deeper(|this| body.region_blocks(region).for_each(|block| this.block(body, block)));
    }
    fn block(&mut self, body: &Body, block: BlockId) {
        let (args, next) = (body.args(block).len(), body.block_successors(block).len());
        let ops = body.block_ops(block).count();
        let line = format!("Block with {args} arguments, {next} successors, and {ops} operations");
        self.line(&line);
        self.deeper(|this| body.block_ops(block).for_each(|op| this.op(body.op(op))));
    }
}

fn show_invalid(job: &mut Job<'_>) -> Result<(), Failed> {
    let cx = job.cx;
    let block = job.body.regions(job.op).first().and_then(|&region| job.body.entry(region));
    let Some(block) = block else { return Err(Failed) };
    let ty = cx.type_attr(cx.function_type(&[], &[]));
    let region = job.body.new_region();
    let entry = job.body.append_block(region);
    let func = forklift_func::FuncOp::make(cx, Loc::UNKNOWN, cx.string("test"), ty, region);
    let func = job.body.insert(func, Place::Start(block));
    let show = |job: &Job<'_>| print_op(cx, job.body.op(func), cx.print_options());
    let before = show(job);
    job.body.insert(forklift_func::ReturnOp::make(cx, Loc::UNKNOWN, &[]), Place::End(entry));
    let after = show(job);
    job.body.erase(func);
    job.print(format!("Invalid operation:\n{before}\nValid operation:\n{after}\n"));
    Ok(())
}
