//! The parts of formats that are written by hand: `custom<...>`.

use forklift_ir::Context;
use forklift_ir::body::OpRef;
use forklift_ir::data::{Attr, Type};
use forklift_ir::declare::format::Element;
use forklift_ir::declare::property::Convert;
use forklift_ir::dialect::Directive;
use forklift_ir::location::Checked;
use forklift_ir::text::{Brackets, FormatState, OpReader, ParsedOp, Printer};

/// A part without functions.
pub const NONE: Directive = Directive {
    name: "",
    is_next: None,
    read: None,
    print: None,
    read_params: None,
    print_params: None,
};

/// Those in the formats of operations.
pub const FOR_OPS: [Directive; 9] = [
    Directive {
        name: "DimensionList",
        read: Some(read_sizes),
        print: Some(|p, _, op| match &op.ints(p.context(), "dimension_list")[..] {
            [] => p.text("[]"),
            sizes => p.sizes(sizes),
        }),
        ..NONE
    },
    // It only shows that a region can be looked at.
    Directive {
        name: "DummyRegionRef",
        read: Some(|_, _, _, _| Ok(())),
        print: Some(|_, _, _| ()),
        ..NONE
    },
    Directive {
        name: "CustomOptionalOperand",
        read: Some(read_operand),
        print: Some(write_operand),
        ..NONE
    },
    Directive {
        name: "OptionalCustomParser",
        is_next: Some(|r| r.text.sees("foo")),
        read: Some(|r, _, _, op| {
            r.text.literal("foo")?;
            let value = r.text.attr()?;
            op.attrs.push((r.text.context().str("attr"), value));
            Ok(())
        }),
        print: Some(|p, _, op| {
            p.text("foo ");
            p.attr(property(p.context(), op, "attr"));
        }),
        ..NONE
    },
    Directive {
        name: "UsingPropertyInCustom",
        read: Some(read_numbers),
        print: Some(|p, _, op| {
            let numbers = op.ints(p.context(), "prop");
            p.text("[");
            p.list(&numbers, |p, number| p.text(&number.to_string()));
            p.text("]");
        }),
        ..NONE
    },
    Directive {
        name: "IntProperty",
        read: Some(|r, _, _, op| read_number(r, op, "first").map(drop)),
        print: Some(|p, _, op| p.text(&number(p.context(), op, "first").to_string())),
        ..NONE
    },
    Directive { name: "SumProperty", read: Some(read_sum), print: Some(write_sum), ..NONE },
    Directive {
        name: "NiceProperties",
        read: Some(|r, _, _, op| {
            let label = match r.text.accept_string() {
                Some(text) => text,
                None => match r.text.accept_word() {
                    Some(word) => word.to_owned(),
                    None => return r.text.refuse("expected valid keyword or string"),
                },
            };
            r.text.literal("is")?;
            let value = i32_number(r)?;
            let label = r.text.context().string(&label);
            keep_pair(r, op, [("label", label), ("value", value)]);
            Ok(())
        }),
        print: Some(|p, _, op| {
            let cx = p.context();
            let all = property(cx, op, "prop");
            let label = cx.entry(all, "label").and_then(|label| cx.as_str(label)).unwrap_or("");
            word_or_string(p, label);
            p.text(&format!(" is {}", entry(cx, all, "value")));
        }),
        ..NONE
    },
    // `1 | 2`
    Directive {
        name: "VersionedProperties",
        read: Some(|r, _, _, op| {
            let first = i32_number(r)?;
            r.text.literal("|")?;
            let second = i32_number(r)?;
            keep_pair(r, op, [("value1", first), ("value2", second)]);
            Ok(())
        }),
        print: Some(|p, _, op| {
            let cx = p.context();
            let all = property(cx, op, "prop");
            p.text(&format!("{} | {}", entry(cx, all, "value1"), entry(cx, all, "value2")));
        }),
        ..NONE
    },
];

/// What is kept for the properties that are C++ classes of the dialect.
pub const CONVERSIONS: [(&str, Convert); 3] = [
    ("MyPropStruct", |cx, attr| match cx.as_str(attr) {
        Some(text) => Ok(cx.string(text)),
        None => Err(format!("Expect StringAttr but got {}", cx.show_attr(attr))),
    }),
    ("PropertiesWithCustomPrint", |cx, attr| {
        is_dict(cx, attr, "TestProperties")?;
        let label = cx.entry(attr, "label").and_then(|label| cx.as_str(label));
        let label = cx.string(label.ok_or("expected StringAttr for key `label`")?);
        Ok(pair(cx, [("label", label), ("value", i32_entry(cx, attr, "value")?)]))
    }),
    ("VersionedProperties", |cx, attr| {
        is_dict(cx, attr, "VersionedProperties")?;
        let values = [i32_entry(cx, attr, "value1")?, i32_entry(cx, attr, "value2")?];
        Ok(pair(cx, [("value1", values[0]), ("value2", values[1])]))
    }),
];

fn is_dict(cx: &Context, attr: Attr, what: &str) -> Result<(), String> {
    match cx.attr_data(attr) {
        forklift_ir::data::AttrData::Dict(_) => Ok(()),
        _ => Err(format!("expected DictionaryAttr to set {what}")),
    }
}

fn i32_entry(cx: &Context, attr: Attr, key: &str) -> Result<Attr, String> {
    let number = cx.entry(attr, key).and_then(|number| cx.as_i64(number));
    // Longer numbers lose their upper bits, as in C++.
    let number = number.ok_or_else(|| format!("expected IntegerAttr for key `{key}`"))? as i32;
    Ok(cx.int(Type::I32, number.into()))
}

fn pair(cx: &Context, entries: [(&str, Attr); 2]) -> Attr {
    cx.dict(entries.map(|(name, value)| (cx.str(name), value)).to_vec())
}

fn keep_pair(r: &OpReader<'_>, op: &mut ParsedOp, entries: [(&str, Attr); 2]) {
    let cx = r.text.context();
    op.own.push((cx.str("prop"), pair(cx, entries)));
}

fn i32_number(r: &mut OpReader<'_>) -> Checked<Attr> {
    let at = r.text.place();
    let number = r.text.integer()?;
    if i32::try_from(number).is_err() {
        return r.text.refuse_at(at, "integer value too large");
    }
    Ok(r.text.context().int(Type::I32, number))
}

fn property(cx: &Context, op: OpRef<'_>, name: &str) -> Attr {
    op.attr(cx, name).unwrap_or(Attr::UNIT)
}

fn number(cx: &Context, op: OpRef<'_>, name: &str) -> i64 {
    cx.as_i64(property(cx, op, name)).unwrap_or(0)
}

fn entry(cx: &Context, dict: Attr, name: &str) -> i64 {
    cx.entry(dict, name).and_then(|number| cx.as_i64(number)).unwrap_or(0)
}

/// Writes a text as a word if it is one, or else in quotes.
pub fn word_or_string(p: &mut Printer<'_>, text: &str) {
    if forklift_ir::text::is_bare_identifier(text) { p.text(text) } else { p.quoted(text) }
}

fn read_sizes<'a>(
    r: &mut OpReader<'a>,
    _: &[Element],
    _: &mut FormatState<'a>,
    op: &mut ParsedOp,
) -> Checked {
    const FAILED: &str = "Failed parsing dimension list.";
    let is_empty = r.text.accept("[");
    let read = if is_empty { r.text.literal("]").map(|()| Vec::new()) } else { r.text.sizes() };
    let sizes = read.map_err(|error| {
        let at = r.text.place();
        r.text.also_refuse(error, at, FAILED.to_owned())
    })?;
    if sizes.is_empty() && !is_empty {
        let hint = "Did you mean an empty list? It must be denoted by \"[]\".";
        return r.text.refuse(format!("{FAILED} {hint}"));
    }
    let cx = r.text.context();
    op.attrs.push((cx.str("dimension_list"), cx.i64_array(&sizes)));
    Ok(())
}

fn read_operand<'a>(
    r: &mut OpReader<'a>,
    parts: &[Element],
    state: &mut FormatState<'a>,
    _: &mut ParsedOp,
) -> Checked {
    let [Element::Operand(slot)] = parts else { unreachable!("the format has one operand") };
    if r.text.accept("(") {
        state.operands[*slot].push(r.operand()?);
        r.text.literal(")")?;
    }
    Ok(())
}

fn write_operand<'a>(p: &mut Printer<'a>, _: &[Element], op: OpRef<'a>) {
    for value in op.operands_in(op.operand_range(p.context(), "optOperand")) {
        p.text("(");
        p.value(value);
        p.text(") ");
    }
}

fn read_numbers<'a>(
    r: &mut OpReader<'a>,
    _: &[Element],
    _: &mut FormatState<'a>,
    op: &mut ParsedOp,
) -> Checked {
    let mut numbers = Vec::new();
    r.text.list_in(Brackets::Square, "", |r| {
        numbers.push(r.integer()?);
        Ok(())
    })?;
    let cx = r.text.context();
    op.own.push((cx.str("prop"), cx.i64_array(&numbers)));
    Ok(())
}

fn read_number(r: &mut OpReader<'_>, op: &mut ParsedOp, name: &str) -> Checked<i64> {
    let number = r.text.integer()?;
    let cx = r.text.context();
    op.own.push((cx.str(name), cx.int(Type::I64, number)));
    Ok(number)
}

/// Reads `4 = 5`: the number, and its sum with the first one.
fn read_sum<'a>(
    r: &mut OpReader<'a>,
    _: &[Element],
    _: &mut FormatState<'a>,
    op: &mut ParsedOp,
) -> Checked {
    let (cx, at) = (r.text.context(), r.text.place());
    let name = cx.str("first");
    let first = op.own.iter().find(|(of, _)| *of == name);
    let first = first.and_then(|&(_, first)| cx.as_i64(first)).unwrap_or(0);
    let second = read_number(r, op, "second")?;
    r.text.literal("=")?;
    if r.text.integer()? != first.wrapping_add(second) {
        return r.text.refuse_at(at, "Expected sum to equal first + second");
    }
    Ok(())
}

fn write_sum<'a>(p: &mut Printer<'a>, _: &[Element], op: OpRef<'a>) {
    let [first, second] = ["first", "second"].map(|name| number(p.context(), op, name));
    p.text(&format!("{second} = {}", first.wrapping_add(second)));
}
