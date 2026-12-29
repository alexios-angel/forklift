//! What C++ adds while the program runs, and what it reads without declaring it.

use std::sync::Arc;

use forklift_ir::dialect::{Dialect, OpDef, ParamDef, Trait};
use forklift_ir::location::Checked;
use forklift_ir::text::{Printer, Reader};

/// Adds the operations, types and attributes that aren't declared.
pub fn add(dialect: &mut Dialect) {
    dialect.types.extend(params("type"));
    dialect.attrs.extend(params("attribute"));
    let op = |name: &str| OpDef { name: format!("test.{name}"), ..OpDef::default() };
    let two_results = OpDef {
        verify: Some(Arc::new(|cx, op| {
            let message = match (op.operands().len(), op.results().len()) {
                (1, 2) => return Ok(()),
                (1, results) => format!("expected 2 results, but had {results}"),
                (operands, _) => format!("expected 1 operand, but had {operands}"),
            };
            Err(op.op_error(cx, &message))
        })),
        ..op("dynamic_one_operand_two_results")
    };
    let with_word = OpDef {
        verify: Some(Arc::new(|cx, op| {
            if op.operands().len() + op.results().len() == 0 {
                return Ok(());
            }
            Err(op.error(cx, "operation should have no operands and no results"))
        })),
        ..written(op("dynamic_custom_parser_printer"), "custom_keyword")
    };
    dialect.ops.extend([
        op("dynamic_generic"),
        op("manual_cpp_op_with_fold"),
        OpDef { traits: vec![Trait::Terminator], ..op("dynamic_terminator") },
        OpDef { traits: vec![Trait::NoTerminator], ..op("dynamic_noterminator") },
        two_results,
        with_word,
        written(op("dialect_custom_printer"), "custom_format"),
        written(op("dialect_custom_format_fallback"), "custom_format_fallback"),
        // It is read from nothing but its name, and printed like an unknown one.
        OpDef { parse: Some(Arc::new(|_, _| Ok(()))), ..op("dialect_custom_printer.with.dot") },
    ]);
}

/// Has an operation written with one word after its name.
fn written(op: OpDef, word: &'static str) -> OpDef {
    OpDef {
        parse: Some(Arc::new(move |r, _| r.text.literal(word))),
        print: Some(Arc::new(move |p, _| p.text(&format!(" {word}")))),
        ..op
    }
}

/// `dynamic_singleton`, `dynamic_pair<a, b>` and `dynamic_custom_assembly_format<a:b>`.
fn params(what: &'static str) -> [ParamDef; 3] {
    let def = |name: &str, count: usize| ParamDef {
        name: name.to_owned(),
        parse: Some(Arc::new(|r, _| Ok(read_list(r)?.into()))),
        print: Some(Arc::new(|p, params| write_list(p, params))),
        verify: Some(Arc::new(move |_, params| match params.len() {
            got if got == count => Ok(()),
            got => Err(format!("expected {count} {what} arguments, but had {got}")),
        })),
        ..ParamDef::default()
    };
    let with_colon = ParamDef {
        parse: Some(Arc::new(|r, _| {
            r.literal("<")?;
            let left = r.attr()?;
            r.literal(":")?;
            let right = r.attr()?;
            r.literal(">")?;
            Ok([left, right].map(Some).into())
        })),
        print: Some(Arc::new(|p, params| {
            for (mark, param) in ["<", ":"].iter().zip(params.iter().flatten()) {
                p.text(mark);
                p.attr(*param);
            }
            p.text(">");
        })),
        ..def("dynamic_custom_assembly_format", 2)
    };
    [def("dynamic_singleton", 0), def("dynamic_pair", 2), with_colon]
}

/// Reads `<a, b>`, `<>` or nothing.
fn read_list(r: &mut Reader<'_>) -> Checked<Vec<Option<forklift_ir::data::Attr>>> {
    let mut list = Vec::new();
    if !r.accept("<") || r.accept(">") {
        return Ok(list);
    }
    list.push(Some(r.attr()?));
    while !r.accept(">") {
        r.literal(",")?;
        list.push(Some(r.attr()?));
    }
    Ok(list)
}

/// Writes what [`read_list`] reads. C++ uses no short names in it.
fn write_list(p: &mut Printer<'_>, params: &[Option<forklift_ir::data::Attr>]) {
    if !params.is_empty() {
        let shown = params.iter().flatten().map(|&param| p.context().show_attr(param));
        let shown = shown.collect::<Vec<_>>().join(", ");
        p.text(&format!("<{shown}>"));
    }
}

/// The dialect `test_dyn`, which exists only while a program runs.
#[must_use]
pub fn second_dialect() -> Dialect {
    let op = OpDef {
        name: "test_dyn.one_result".to_owned(),
        verify: Some(Arc::new(|cx, op| {
            if op.operands().len() == 0 && op.results().len() == 1 && op.regions().is_empty() {
                return Ok(());
            }
            Err(op.error(cx, "expected a single result, no operands and no regions"))
        })),
        ..OpDef::default()
    };
    Dialect { name: "test_dyn".to_owned(), ops: vec![op], ..Dialect::default() }
}
