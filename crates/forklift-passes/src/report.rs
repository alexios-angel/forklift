//! Passes that change nothing and print something: `print-ir` and `print-op-stats`.
//!
//! The texts follow `mlir/lib/Transforms/{PrintIR,OpStats}.cpp` of LLVM 23.1.4.

use std::collections::BTreeMap;
use std::fmt::Write as _;

use forklift_ir::Context;
use forklift_ir::body::OpRef;
use forklift_ir::text::{PrintOptions, print_op};

use crate::options::{Kind, OptionDef};
use crate::pass::Pass;

/// `print-ir`
pub fn print_module() -> Pass {
    let label = OptionDef::new("label", Kind::Text, "", "Label");
    Pass::with_options("print-ir", "Print IR on the debug stream", [label], |setup| {
        let label = setup.options.text("label");
        let space = if label.is_empty() { "" } else { " " };
        let title = format!("// -----// IR Dump{space}{label} //----- //\n");
        Ok(Box::new(move |job| {
            let options = PrintOptions { local_scope: true, ..PrintOptions::default() };
            job.show(format!("{title}{}\n", print_op(job.cx, job.target(), &options)));
            Ok(())
        }))
    })
    .titled("PrintIRPass")
}

/// How often each kind of operation is there, sorted by name.
type Counts<'a> = BTreeMap<&'a str, usize>;

/// `print-op-stats`
pub fn print_counts() -> Pass {
    let json = OptionDef::new("json", Kind::Flag, false, "print the stats as JSON");
    Pass::with_options("print-op-stats", "Print statistics of operations", [json], |setup| {
        let show = if setup.options.flag("json") { as_json } else { as_table };
        Ok(Box::new(move |job| {
            let mut counts = Counts::new();
            count(job.cx, job.target(), &mut counts);
            job.show(show(&counts));
            Ok(())
        }))
    })
    .titled("PrintOpStatsPass")
}

fn count<'a>(cx: &'a Context, op: OpRef<'_>, counts: &mut Counts<'a>) {
    *counts.entry(cx.op_name(op.name())).or_default() += 1;
    op.directly_inside().for_each(|inner| count(cx, inner, counts));
}

fn as_table(counts: &Counts<'_>) -> String {
    let parts = |name: &'_ str| -> (String, String) {
        let (dialect, name) = name.split_once('.').unwrap_or(("", name));
        (dialect.to_owned(), name.to_owned())
    };
    let names: Vec<_> = counts.iter().map(|(name, count)| (parts(name), count)).collect();
    let dialects = names.iter().map(|((dialect, _), _)| dialect.len()).max().unwrap_or(0) + 2;
    let ops = names.iter().map(|((_, name), _)| name.len()).max().unwrap_or(0);
    let mut text = String::from("Operations encountered:\n-----------------------\n");
    for ((dialect, name), count) in names {
        let dot = if dialect.is_empty() { ' ' } else { '.' };
        let _ = writeln!(text, "{dialect:>dialects$}{dot}{name:<ops$} , {count}");
    }
    text
}

fn as_json(counts: &Counts<'_>) -> String {
    let lines: Vec<_> =
        counts.iter().map(|(name, count)| format!("  \"{name}\" : {count}")).collect();
    let end = if lines.is_empty() { "" } else { "\n" };
    format!("{{\n{}{end}}}\n", lines.join(",\n"))
}
