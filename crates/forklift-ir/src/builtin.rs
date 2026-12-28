//! The `builtin` dialect: the module, and casts that wait for a conversion to end.

use std::sync::Arc;

use crate::body::OpRef;
use crate::context::Context;
use crate::dialect::{Dialect, OpDef, Trait};
use crate::location::{Checked, Diagnostic};
use crate::text::{OpReader, ParsedOp, Printer};

/// The dialect, which every context has.
#[must_use]
pub fn dialect() -> Dialect {
    let module = OpDef {
        name: "builtin.module".into(),
        properties: vec!["sym_name".into(), "sym_visibility".into()],
        traits: vec![
            Trait::IsolatedFromAbove,
            Trait::ZeroOperands,
            Trait::ZeroResults,
            Trait::SingleBlock,
            Trait::NoTerminator,
            Trait::SymbolTable,
            Trait::GraphRegion,
            Trait::DefaultDialect,
        ],
        verify: Some(Arc::new(verify_module)),
        print: Some(Arc::new(print_module)),
        parse: Some(Arc::new(parse_module)),
        ..OpDef::default()
    };
    let cast = OpDef {
        name: "builtin.unrealized_conversion_cast".into(),
        verify: Some(Arc::new(verify_cast)),
        print: Some(Arc::new(print_cast)),
        parse: Some(Arc::new(parse_cast)),
        ..OpDef::default()
    };
    Dialect { name: "builtin".into(), ops: vec![module, cast], ..Dialect::default() }
}

fn verify_module(cx: &Context, op: OpRef<'_>) -> Checked {
    let &[region] = op.regions() else {
        return Err(op.op_error(cx, "requires one region"));
    };
    if op.body.single_block(region).is_none() {
        let message = "region #0 ('bodyRegion') failed to verify constraint: region with 1 blocks";
        return Err(op.op_error(cx, message));
    }
    let entries = cx.entries(op.body.attrs(op.id)).iter();
    match entries.map(|entry| cx.text(entry.0)).find(|name| !name.contains('.')) {
        None => Ok(()),
        Some(name) => Err(Diagnostic::error(
            op.loc(),
            format!(
                "'builtin.module' op can only contain attributes with dialect-prefixed names, \
                 found: '{name}'"
            ),
        )),
    }
}

fn print_module<'a>(p: &mut Printer<'a>, op: OpRef<'a>) {
    let cx = p.context();
    if let Some(name) = op.attr(cx, "sym_name").and_then(|name| cx.as_str(name)) {
        p.text(" ");
        p.symbol(name);
    }
    p.optional_dict(&op.all_attrs(cx), true, &["sym_name"]);
    p.text(" ");
    // A module that wasn't checked may have none.
    if let Some(&region) = op.regions().first() {
        p.region(region, true, true, false);
    }
}

fn parse_module(r: &mut OpReader<'_>, op: &mut ParsedOp) -> Checked {
    let cx = r.text.context();
    if let Some(name) = r.optional_symbol_name() {
        op.attrs.push((cx.str("sym_name"), cx.string(cx.text(name))));
    }
    r.optional_dict(true, op)?;
    let region = r.region(false)?;
    if r.body().entry(region).is_none() {
        r.body().append_block(region);
    }
    op.regions.push(region);
    Ok(())
}

fn verify_cast(_: &Context, op: OpRef<'_>) -> Checked {
    if op.results().len() == 0 {
        let message = "'builtin.unrealized_conversion_cast' op expected at least one result for \
                       cast operation";
        return Err(Diagnostic::error(op.loc(), message));
    }
    Ok(())
}

fn print_cast<'a>(p: &mut Printer<'a>, op: OpRef<'a>) {
    if op.operands().len() > 0 {
        p.text(" ");
        p.values(op.operands());
        p.text(" : ");
        p.types(op.operand_types());
    }
    p.text(" to ");
    p.types(op.result_types());
    p.optional_dict(&op.all_attrs(p.context()), false, &[]);
}

fn parse_cast(r: &mut OpReader<'_>, op: &mut ParsedOp) -> Checked {
    let at = r.text.place();
    let operands = r.operands()?;
    if !operands.is_empty() {
        r.text.expect(":", "expected ':'")?;
        let types = r.text.types()?;
        r.resolve_all(&operands, &types, at, op)?;
    }
    r.text.expect("to", "expected 'to'")?;
    op.results = r.text.types()?.into();
    r.optional_dict(false, op)
}
