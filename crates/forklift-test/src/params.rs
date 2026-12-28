//! Types and attributes whose text or checks aren't declared.

use std::sync::Arc;

use forklift_ir::Context;
use forklift_ir::body::OpRef;
use forklift_ir::data::{Attr, AttrData, DYNAMIC, Params, Type};
use forklift_ir::declare::format::Element;
use forklift_ir::dialect::{Dialect, Directive};
use forklift_ir::float::FloatKind;
use forklift_ir::location::Checked;
use forklift_ir::symbol::SymbolTable;
use forklift_ir::text::{Printer, Reader, TypeSuffix};

use crate::directives::{NONE, word_or_string};

/// Adds what is written by hand to the types and attributes.
pub fn add(dialect: &mut Dialect) {
    dialect.type_mut("dense_element").elements_as = Some(Type::I32);
    let int = dialect.type_mut("int");
    int.parse = Some(Arc::new(|r, _| read_int(r)));
    int.print = Some(Arc::new(|p, params| {
        let [width, sign] = [0, 1].map(|at| number(p.context(), params, at));
        p.text(&format!("<{}, {width}>", SIGNS[usize::try_from(sign).unwrap_or(0)][1]));
    }));
    int.verify = Some(Arc::new(|cx, params| {
        // C++ refuses it too, and doesn't say why.
        if number(cx, params, 0) > 8 { Err("expected at most 8 bits".to_owned()) } else { Ok(()) }
    }));
    let elements = dialect.attr_mut("i64_elements");
    elements.parse = Some(Arc::new(read_elements));
    elements.print = Some(Arc::new(write_elements));
    elements.verify = Some(Arc::new(verify_elements));
    let three = dialect.attr_mut("sub_elements_access");
    three.parse = Some(Arc::new(|r, _| {
        r.literal("<")?;
        let first = r.attr()?;
        r.literal(",")?;
        let second = r.attr()?;
        r.literal(",")?;
        let third = r.attr()?;
        r.literal(">")?;
        Ok([first, second, third].map(Some).into())
    }));
    three.print = Some(Arc::new(|p, params| {
        p.text("<");
        p.list(params.iter().flatten(), |p, &attr| p.attr(attr));
        p.text(">");
    }));
    dialect.attr_mut("symbol_ref_attr").symbol_uses = Some(check_symbol);
    dialect.directives.extend(PARTS);
}

/// The words for no sign, a sign that can be there, and none that ever is.
const SIGNS: [[&str; 2]; 3] = [["n", "none"], ["s", "signed"], ["u", "unsigned"]];

/// Reads `<unsigned, 8>`.
fn read_int(r: &mut Reader<'_>) -> Checked<Params> {
    r.literal("<")?;
    let at = r.place();
    let Some(word) = r.accept_word() else {
        return r.refuse("expected valid keyword");
    };
    let is_word = |words: &[&str; 2]| words.iter().any(|it| it.eq_ignore_ascii_case(word));
    let Some(sign) = SIGNS.iter().position(is_word) else {
        return r.refuse_at(at, "expected signed, unsigned, or none");
    };
    r.literal(",")?;
    let width = r.integer_in(0..=i32::MAX.into())?;
    r.literal(">")?;
    let cx = r.context();
    Ok([width as i64, sign as i64].map(|number| Some(cx.int(Type::I64, number))).into())
}

fn number(cx: &Context, params: &Params, at: usize) -> i64 {
    params[at].and_then(|number| cx.as_i64(number)).unwrap_or(0)
}

/// Reads `<[1, 2]>`.
fn read_elements(r: &mut Reader<'_>, ty: Option<Type>) -> Checked<Params> {
    let cx = r.context();
    let mut numbers = Vec::new();
    r.literal("<")?;
    r.literal("[")?;
    while r.sees_integer() {
        let number = r.integer_in(0..=u64::MAX.into())?;
        numbers.push(cx.int(Type::I64, (number as u64).cast_signed()));
        if !r.accept(",") {
            break;
        }
    }
    r.literal("]")?;
    r.literal(">")?;
    Ok([ty.map(|ty| cx.type_attr(ty)), Some(cx.array(&numbers))].into())
}

fn write_elements(p: &mut Printer<'_>, params: &Params) {
    let cx = p.context();
    let numbers = params[1].and_then(|numbers| cx.as_array(numbers)).unwrap_or(&[]);
    p.text("<[");
    p.list(numbers, |p, &number| {
        let number = cx.as_i64(number).unwrap_or(0).cast_unsigned();
        p.text(&number.to_string());
    });
    p.text("]>");
}

fn verify_elements(cx: &Context, params: &Params) -> Result<(), String> {
    let ty = params[0].and_then(|ty| cx.as_type(ty)).unwrap_or(Type::NONE);
    // In C++ this stops the program.
    let shape = cx.shape(ty).filter(|shape| !shape.contains(&DYNAMIC));
    let shape = shape.ok_or("expected a type with a static shape")?;
    let got = params[1].and_then(|numbers| cx.as_array(numbers)).map_or(0, <[Attr]>::len);
    let wanted = shape.iter().try_fold(1, |all: i64, &size| all.checked_mul(size));
    if wanted != i64::try_from(got).ok() {
        let wanted = wanted.map_or("too many".to_owned(), |wanted| wanted.to_string());
        return Err(format!(
            "number of elements does not match the provided shape type, got: {got}, but expected: \
             {wanted}"
        ));
    }
    if shape.len() != 1 || cx.element_type(ty) != Some(Type::I64) {
        let ty = cx.show_type(ty);
        return Err(format!("expected single rank 64-bit shape type, but got: {ty}"));
    }
    Ok(())
}

fn check_symbol(cx: &Context, op: OpRef<'_>, params: &Params, table: &SymbolTable<'_>) -> Checked {
    let symbol = params[0].unwrap_or(Attr::UNIT);
    if table.find(cx, symbol).is_some() {
        return Ok(());
    }
    let message = format!(
        "TestSymbolRefAttr::verifySymbolUses: '{}' does not reference a valid symbol",
        cx.show_attr(symbol)
    );
    Err(op.op_error(cx, &message))
}

/// The parts of formats: `custom<...>`.
const PARTS: [Directive; 4] = [
    Directive {
        name: "ConditionalAlias",
        read_params: Some(|r, parts, values| {
            let (cx, at) = (r.context(), r.place());
            let value = match r.accept_string().or_else(|| r.accept_word().map(str::to_owned)) {
                Some(text) => cx.string(&text),
                None => r.attr()?,
            };
            if cx.as_str(value).is_none() {
                return r.refuse_at(at, "invalid kind of attribute specified");
            }
            values[slot(&parts[0])] = Some(value);
            Ok(())
        }),
        print_params: Some(|p, parts, values| {
            let value = values[slot(&parts[0])].unwrap_or(Attr::UNIT);
            if !p.attr_name(value) {
                word_or_string(p, p.context().as_str(value).unwrap_or_default());
            }
        }),
        ..NONE
    },
    Directive {
        name: "CustomFloatAttr",
        read_params: Some(read_float),
        print_params: Some(|p, parts, values| {
            p.attr(values[slot(&parts[0])].unwrap_or(Attr::UNIT));
            p.text(" : ");
            p.attr_with(values[slot(&parts[1])].unwrap_or(Attr::UNIT), TypeSuffix::Omit);
        }),
        ..NONE
    },
    Directive {
        name: "CustomStructAttr",
        read_params: Some(|r, parts, values| {
            let size = if r.accept("?") { DYNAMIC } else { r.integer()? };
            values[slot(&parts[0])] = Some(r.context().int(Type::I64, size));
            Ok(())
        }),
        print_params: Some(|p, parts, values| match number(p.context(), values, slot(&parts[0])) {
            DYNAMIC => p.text("?"),
            size => p.text(&size.to_string()),
        }),
        ..NONE
    },
    Directive {
        name: "CustomOptStructFieldAttr",
        read_params: Some(|r, parts, values| {
            let (cx, at) = (r.context(), r.place());
            let value = if r.sees_integer() {
                let number = r.integer()?;
                cx.array(&[cx.int(Type::I64, number)])
            } else {
                r.attr()?
            };
            if cx.as_array(value).is_none() {
                return r.refuse_at(at, "invalid kind of attribute specified");
            }
            values[slot(&parts[0])] = Some(value);
            Ok(())
        }),
        print_params: Some(|p, parts, values| {
            let (cx, value) = (p.context(), values[slot(&parts[0])].unwrap_or(Attr::UNIT));
            match cx.as_array(value) {
                Some(&[one]) if matches!(cx.attr_data(one), AttrData::Integer { .. }) => {
                    p.text(&cx.as_i64(one).unwrap_or(0).to_string());
                }
                _ => p.attr(value),
            }
        }),
        ..NONE
    },
];

fn slot(part: &Element) -> usize {
    let Element::Attr(slot) = part else { unreachable!("the formats give parameters") };
    *slot
}

/// Reads `"float" : 1.0`.
fn read_float(r: &mut Reader<'_>, parts: &[Element], values: &mut [Option<Attr>]) -> Checked {
    let Some(name) = r.accept_string() else {
        return r.refuse("expected string");
    };
    r.literal(":")?;
    let kind = match &*name {
        "float" => FloatKind::F32,
        "double" => FloatKind::F64,
        "fp80" => FloatKind::F80,
        _ => return r.refuse("unknown float type, expected 'float', 'double' or 'fp80'"),
    };
    let value = r.float_of(kind)?;
    let cx = r.context();
    values[slot(&parts[0])] = Some(cx.string(&name));
    values[slot(&parts[1])] = Some(cx.float_attr(cx.float_type(kind), value));
    Ok(())
}
