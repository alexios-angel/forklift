//! Checks that a declaration can't express.

use forklift_ir::Context;
use forklift_ir::body::OpRef;
use forklift_ir::data::{Attr, AttrData, Str, Type, TypeData};
use forklift_ir::dialect::{AttrPlace, OwnCheck};
use forklift_ir::location::{Checked, Diagnostic, Severity};
use forklift_ir::symbol::SymbolTable;

/// Checks that come before those of the operations inside.
pub const BEFORE_REGIONS: [OwnCheck; 6] = [
    ("attr_with_trait", attr_with_trait),
    ("compare", compare),
    ("reify_bound", reify_bound),
    ("result_type_with_trait", result_type_with_trait),
    ("verifiers", |cx, op| {
        say(cx, op, "success run of verifier");
        Ok(())
    }),
    ("with_bounds", with_bounds),
];

/// Checks that come after them.
pub const AFTER_REGIONS: [OwnCheck; 1] = [("verifiers", |cx, op| {
    say(cx, op, "success run of region verifier");
    Ok(())
})];

/// Says that a check has run. In C++ this one also makes sure that the operations before and inside
/// were checked. Here they always were.
fn say(cx: &Context, op: OpRef<'_>, message: &str) {
    cx.remark(*Diagnostic::new(Severity::Remark, op.loc(), message));
}

/// Refuses an attribute that is there to be refused.
pub fn check_attr(cx: &Context, op: OpRef<'_>, _: AttrPlace, (name, _): (Str, Attr)) -> Checked {
    if cx.text(name) == "test.invalid_attr" {
        return Err(op.error(cx, "invalid to use 'test.invalid_attr'"));
    }
    Ok(())
}

/// Checks that a call is about a function.
pub fn call(cx: &Context, op: OpRef<'_>, table: &SymbolTable<'_>) -> Checked {
    let callee = op.attr(cx, "callee").unwrap_or(Attr::UNIT);
    if table.find(cx, callee).is_some_and(|found| found.signature(cx).is_some()) {
        return Ok(());
    }
    let name = cx.as_symbol(callee).map_or("", |(name, _)| cx.text(name));
    Err(op.op_error(cx, &format!("'{name}' does not reference a valid function")))
}

/// Whether a type is an integer of some width, with or without a sign.
pub fn is_integer(cx: &Context, ty: Type) -> bool {
    matches!(cx.type_data(ty), TypeData::Integer { .. })
}

fn result_type_with_trait(cx: &Context, op: OpRef<'_>) -> Checked {
    let has_trait = op.result_types().next().is_some_and(|ty| match cx.type_data(ty) {
        TypeData::Dialect { definition, .. } => {
            cx.type_def(*definition).1.interfaces.iter().any(|name| name == "TestTypeTrait")
        }
        _ => false,
    });
    if has_trait {
        return Ok(());
    }
    Err(op.error(cx, "result type should have trait 'TestTypeTrait'"))
}

fn attr_with_trait(cx: &Context, op: OpRef<'_>) -> Checked {
    let has_trait = op.attr(cx, "attr").is_some_and(|attr| match cx.attr_data(attr) {
        AttrData::Dialect { definition, .. } => {
            cx.attr_def(*definition).1.interfaces.iter().any(|name| name == "TestAttrTrait")
        }
        _ => false,
    });
    if has_trait {
        return Ok(());
    }
    Err(op.error(cx, "'attr' attribute should have trait 'TestAttrTrait'"))
}

fn with_bounds(cx: &Context, op: OpRef<'_>) -> Checked {
    let bound = op.attr(cx, "umin").and_then(|bound| cx.as_int(bound)).map(|bound| bound.width());
    let wanted = op.result_types().next().map(|ty| cx.scalar_type(ty));
    let is_whole = |ty: &Type| is_integer(cx, *ty) || *ty == Type::INDEX;
    let wanted = wanted.filter(is_whole).and_then(|ty| cx.width(ty));
    match (bound, wanted) {
        (Some(bound), Some(wanted)) if bound != wanted => {
            let message = format!(
                "bound attribute width ({bound}) does not match result type width ({wanted})"
            );
            Err(op.op_error(cx, &message))
        }
        _ => Ok(()),
    }
}

fn compare(cx: &Context, op: OpRef<'_>) -> Checked {
    let map = |name| match op.attr(cx, name).map(|map| cx.attr_data(map)) {
        Some(AttrData::Map(map)) => Some((map.dims + map.symbols) as usize),
        _ => None,
    };
    let (left, right) = (map("lhs_map"), map("rhs_map"));
    if op.attr(cx, "compose").is_some() && (left.is_some() || right.is_some()) {
        let message = "'compose' not supported when 'lhs_map' or 'rhs_map' is present";
        return Err(op.op_error(cx, message));
    }
    let (wanted, got) = (left.unwrap_or(1) + right.unwrap_or(1), op.operands().len());
    if wanted != got {
        return Err(op.op_error(cx, &format!("expected {wanted} operands, but got {got}")));
    }
    Ok(())
}

fn reify_bound(cx: &Context, op: OpRef<'_>) -> Checked {
    let message = bound_type_problem(cx, op).or_else(|| variable_problem(cx, op)).or_else(|| {
        let has = |name| op.attr(cx, name).is_some();
        let is_scalable = has("scalable");
        if is_scalable && has("constant") {
            Some("'scalable' and 'constant' are mutually exlusive".to_owned())
        } else if has("vscale_min") != is_scalable || has("vscale_max") != is_scalable {
            Some("expected 'vscale_min' if and only if 'scalable'".to_owned())
        } else {
            None
        }
    });
    message.map_or(Ok(()), |message| Err(op.op_error(cx, &message)))
}

fn bound_type_problem(cx: &Context, op: OpRef<'_>) -> Option<String> {
    let ty = op.attr(cx, "type").and_then(|ty| cx.as_str(ty)).unwrap_or("EQ");
    let is_right = ["EQ", "LB", "UB"].contains(&ty);
    (!is_right).then(|| format!("invalid bound type '{ty}', expected 'EQ', 'LB', or 'UB'"))
}

fn variable_problem(cx: &Context, op: OpRef<'_>) -> Option<String> {
    let ty = op.operand_types().next()?;
    let has_dim = op.attr(cx, "dim").is_some();
    let problem = if cx.element_type(ty).is_some() {
        (!has_dim).then_some("expected 'dim' attribute for shaped type variable")
    } else if is_integer(cx, ty) && op.attr(cx, "allow_integer_type").is_none() {
        Some("integer variable requires 'allow_integer_type'")
    } else if is_integer(cx, ty) || ty == Type::INDEX {
        has_dim.then_some("unexpected 'dim' attribute for index/integer variable")
    } else {
        Some("expected index-typed/integer-typed variable or shape type variable")
    };
    problem.map(str::to_owned)
}
