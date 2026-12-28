//! Names for values and blocks, and short names for types and attributes.

use forklift_ir::Context;
use forklift_ir::body::{OpRef, RegionId, ValueId};
use forklift_ir::data::{Attr, AttrData, Type, TypeData};
use forklift_ir::declare::condition::Subject;
use forklift_ir::dialect::Dialect;
use forklift_ir::interfaces::SetName;

/// Has the operations name their results, arguments and blocks.
pub fn add(dialect: &mut Dialect) {
    dialect.type_mut("op_asm_type_interface").value_name = Some("op_asm_type_interface".to_owned());
    for name in ["custom_result_name", "string_attr_pretty_name"] {
        dialect.op_mut(name).interfaces.result_names =
            Some(|cx, op, set| name_all(cx, op, "names", op.results(), set));
    }
    dialect.op_mut("result_name_from_type").interfaces.result_names =
        Some(|cx, op, set| name_by_type(cx, op, op.results(), set));
    dialect.op_mut("polyfor").interfaces.argument_names = Some(|cx, op, _, set| {
        name_all(cx, op, "arg_names", op.entry_args(0).iter().copied(), set);
    });
    dialect.op_mut("block_argument_name_from_type").interfaces.argument_names = Some(name_args);
    dialect.op_mut("block_names").interfaces.block_name = Some(|number| format!("foo{number}"));
    dialect.short_name = Some(short_name);
}

/// Gives values the names in an attribute. An empty one is none.
fn name_all(
    cx: &Context,
    op: OpRef<'_>,
    attr: &str,
    values: impl Iterator<Item = ValueId>,
    set: SetName<'_>,
) {
    let names = op.attr(cx, attr).and_then(|names| cx.as_array(names)).unwrap_or(&[]);
    for (value, &name) in values.zip(names) {
        if let Some(name) = cx.as_str(name).filter(|name| !name.is_empty()) {
            set(value, name);
        }
    }
}

fn name_by_type(
    cx: &Context,
    op: OpRef<'_>,
    values: impl Iterator<Item = ValueId>,
    set: SetName<'_>,
) {
    for value in values {
        if let Some(name) = cx.value_name(op.body.type_of(value)) {
            set(value, name);
        }
    }
}

fn name_args(cx: &Context, op: OpRef<'_>, region: RegionId, set: SetName<'_>) {
    let args = op.body.region_blocks(region).flat_map(|block| op.body.args(block));
    name_by_type(cx, op, args.copied(), set);
}

fn short_name(cx: &Context, subject: Subject) -> Option<String> {
    match subject {
        Subject::Type(ty) => name_type(cx, ty),
        Subject::Attr(attr) => name_attr(cx, attr),
    }
}

fn name_type(cx: &Context, ty: Type) -> Option<String> {
    if let TypeData::Tuple(types) = cx.type_data(ty) {
        let is_simple = |&ty: &Type| own_type(cx, ty).is_some_and(|(name, _)| name == "smpla");
        let is_named = !types.is_empty() && types.iter().all(is_simple);
        return is_named.then(|| "test_tuple".to_owned());
    }
    let (name, params) = own_type(cx, ty)?;
    if name == "op_asm_type_interface" {
        return Some("op_asm_type_interface_type".to_owned());
    }
    let numbers: Vec<_> = params.iter().map(|&param| cx.as_i64(param?)).collect();
    // `!test.int<unsigned, 8>`
    (name == "int" && numbers == [Some(8), Some(2)]).then(|| "test_ui8".to_owned())
}

/// The name and the parameters of a type, if it is one of this dialect.
fn own_type(cx: &Context, ty: Type) -> Option<(&str, &[Option<Attr>])> {
    let TypeData::Dialect { definition, params } = cx.type_data(ty) else { return None };
    let (dialect, def) = cx.type_def(*definition);
    (dialect.name == "test").then_some((&*def.name, params))
}

fn name_attr(cx: &Context, attr: Attr) -> Option<String> {
    let name = match cx.attr_data(attr) {
        AttrData::String { text, .. } => name_text(cx.text(*text).strip_prefix("alias_test:")?)?,
        AttrData::Dialect { definition, params, .. } => {
            let (dialect, def) = cx.attr_def(*definition);
            let first = params.first().copied().flatten().and_then(|text| cx.as_str(text))?;
            match (&*dialect.name, &*def.name) {
                ("test", "op_asm_attr_interface") => {
                    return Some(format!("op_asm_attr_interface_{first}"));
                }
                ("test", "nested_alias") => name_nested(first)?,
                _ => return None,
            }
        }
        _ => return None,
    };
    Some(name.to_owned())
}

/// Names that need changes before they can be printed, or that get into each other's way.
fn name_text(text: &str) -> Option<&'static str> {
    Some(match text {
        "dot_in_name" => "test.alias",
        "trailing_digit" => "test_alias0",
        "trailing_digit_conflict_a" => "test_alias_conflict0_1_1_1",
        "trailing_digit_conflict_b" | "trailing_digit_conflict_c" => "test_alias_conflict0",
        "trailing_digit_conflict_d" => "test_alias_conflict0_",
        "trailing_digit_conflict_e" | "trailing_digit_conflict_f" => "test_alias_conflict0_1",
        "trailing_digit_conflict_g" => "test_alias_conflict0_1_",
        "trailing_digit_conflict_h" => "test_alias_conflict0_1_1",
        "prefixed_digit" => "0_test_alias",
        "prefixed_symbol" => "%test",
        "tensor_encoding" => "test_encoding",
        _ => return None,
    })
}

fn name_nested(text: &str) -> Option<&'static str> {
    match text.strip_prefix("alias_test:trailing_digit_conflict_base")? {
        "" | "_conflict" => Some("unique_base"),
        "1" => Some("unique_base1"),
        _ => None,
    }
}
