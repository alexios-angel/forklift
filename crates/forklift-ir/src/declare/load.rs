//! Reads the TOML file of a dialect.

use std::sync::Arc;

use rustc_hash::FxHashMap;
use serde::Deserialize;
use toml::{Table, Value};

use super::format::{self, Element, Format};
use super::{
    AttrSlot, BlockPlace, ByHand, Cases, Condition, Constraint, Count, Derived, Effect, ParamKind,
    ParamSlot, Property, RegionSlot, Rule, Shape, Slot, SuccessorSlot,
};
use crate::dialect::{Dialect, OpDef, ParamDef, Trait};

/// The file as TOML has it.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct File {
    name: String,
    #[serde(default)]
    allows_unknown: bool,
    #[serde(default, rename = "type_constraint")]
    types: Table,
    #[serde(default, rename = "attr_constraint")]
    attrs: Table,
    #[serde(default, rename = "property")]
    properties: Table,
    #[serde(default, rename = "enum")]
    enums: Table,
    #[serde(default, rename = "type")]
    declared_types: Table,
    #[serde(default, rename = "attr")]
    declared_attrs: Table,
    #[serde(default)]
    op: Table,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct ConstraintText {
    summary: String,
    is: String,
    class: Option<String>,
    #[serde(rename = "type")]
    only_type: Option<String>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct PropertyText {
    summary: String,
    kind: String,
    is: Option<String>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct EnumText {
    summary: String,
    cpp: String,
    width: u32,
    cases: Table,
    separator: Option<String>,
    #[serde(default)]
    groups_first: bool,
    #[serde(default)]
    is_attribute: bool,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct ParamText {
    #[serde(default, rename = "summary")]
    _summary: String,
    record: Option<String>,
    #[serde(default)]
    params: Table,
    #[serde(default)]
    cpp: FxHashMap<String, String>,
    typed_by: Option<String>,
    #[serde(default)]
    alias: bool,
    #[serde(default)]
    interfaces: Vec<String>,
    #[serde(default)]
    by_hand: Vec<String>,
    format: Option<String>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct OpText {
    #[serde(default)]
    summary: String,
    class: Option<String>,
    #[serde(default)]
    operands: Table,
    #[serde(default)]
    results: Table,
    #[serde(default)]
    properties: Table,
    #[serde(default)]
    attributes: Table,
    #[serde(default)]
    regions: Table,
    #[serde(default)]
    successors: Table,
    #[serde(default)]
    traits: Vec<String>,
    #[serde(default)]
    interfaces: Vec<String>,
    #[serde(default)]
    effects: Vec<String>,
    #[serde(default)]
    by_hand: Vec<String>,
    format: Option<String>,
}

type Constraints = FxHashMap<String, Arc<Constraint>>;

/// What the parts of operations can be, by name.
struct Known {
    types: Constraints,
    attrs: Constraints,
    properties: Constraints,
}

/// Reads the declarations of a dialect.
///
/// # Errors
/// What is wrong with the file, and where.
pub fn load(text: &str) -> Result<Dialect, String> {
    let file: File = toml::from_str(text).map_err(|error| error.to_string())?;
    let mut attrs = constraints(file.attrs)?;
    let mut enums = Vec::new();
    for (name, value) in file.enums {
        let cases = cases(&name, value).map_err(|error| format!("enum {name}: {error}"))?;
        attrs.insert(name, Arc::new(cases.1));
        enums.push(cases.0);
    }
    let known =
        Known { types: constraints(file.types)?, attrs, properties: properties(file.properties)? };
    let op = |(name, value): (String, Value)| {
        op(&name, value, &known)
            .and_then(|shape| definition(format!("{}.{name}", file.name), shape))
            .map_err(|error| format!("op {name}: {error}"))
    };
    let ops = file.op.into_iter().map(op).collect::<Result<_, _>>()?;
    Ok(Dialect {
        name: file.name,
        allows_unknown: file.allows_unknown,
        ops,
        types: declared(file.declared_types)?,
        attrs: declared(file.declared_attrs)?,
        enums,
        ..Dialect::default()
    })
}

fn definition(name: String, shape: Shape) -> Result<OpDef, String> {
    let traits = shape.rules.iter().filter_map(|rule| match rule {
        Rule::Trait(what) => Some(*what),
        Rule::ImplicitEnd(_) => Some(Trait::SingleBlock),
        _ => None,
    });
    let mut traits: Vec<_> = traits.collect();
    if shape.operands.is_empty() {
        traits.push(Trait::ZeroOperands);
    }
    if shape.results.is_empty() {
        traits.push(Trait::ZeroResults);
    }
    if shape.has_interface("SymbolOpInterface") || shape.has_interface("FunctionOpInterface") {
        traits.push(Trait::Symbol);
    }
    let mut properties: Vec<_> = shape.attrs.iter().map(|attr| attr.name.clone()).collect();
    if traits.contains(&Trait::OperandSegments) {
        properties.push("operandSegmentSizes".to_owned());
    }
    if traits.contains(&Trait::ResultSegments) {
        properties.push("resultSegmentSizes".to_owned());
    }
    let format = shape.format.as_ref().map(|text| Format::new(text, &shape)).transpose()?;
    let (format, shape) = (format.map(Arc::new), Some(Arc::new(shape)));
    Ok(OpDef { name, properties, traits, shape, format, ..OpDef::default() })
}

/// Reads declarations of types or of attributes.
fn declared(table: Table) -> Result<Vec<ParamDef>, String> {
    let one = |(name, value): (String, Value)| {
        param_def(&name, value).map_err(|error| format!("{name}: {error}"))
    };
    table.into_iter().map(one).collect()
}

fn param_def(name: &str, value: Value) -> Result<ParamDef, String> {
    let mut text: ParamText = part(value)?;
    let mut params = each(text.params, param_slot)?;
    params.iter_mut().for_each(|slot| slot.cpp = text.cpp.remove(&slot.name));
    let find = |name: &str| params.iter().position(|slot| slot.name == name);
    let typed_by = text.typed_by.as_deref().map(|name| {
        find(name).ok_or_else(|| format!("typed_by names '{name}', which isn't a parameter"))
    });
    let element = |name: &str| find(name).map(Element::Attr);
    let format = text.format.as_deref().map(|text| format::parse(text, &element)).transpose()?;
    let typed_by = typed_by.transpose()?;
    Ok(ParamDef {
        name: name.to_owned(),
        typed_by,
        format,
        params,
        record: text.record,
        interfaces: text.interfaces,
        by_hand: text.by_hand.iter().map(|text| by_hand(text)).collect::<Result<_, _>>()?,
        alias: text.alias,
        ..ParamDef::default()
    })
}

/// Reads `int`, `enum Name?` or `[string] = []`.
fn param_slot(name: String, text: &str) -> Result<ParamSlot, String> {
    let (kind, default) = match text.split_once(" = ") {
        Some((kind, default)) => (kind, Some(default.to_owned())),
        None => (text, None),
    };
    let (kind, optional) = match kind.strip_suffix('?') {
        Some(kind) => (kind, true),
        None => (kind, false),
    };
    Ok(ParamSlot { name, kind: param_kind(kind)?, optional, default, cpp: None })
}

fn param_kind(text: &str) -> Result<ParamKind, String> {
    if let Some(item) = text.strip_prefix('[').and_then(|text| text.strip_suffix(']')) {
        return param_kind(item).map(|item| ParamKind::List(Box::new(item)));
    }
    if let Some(name) = text.strip_prefix("enum ") {
        return Ok(ParamKind::Case(name.to_owned()));
    }
    let declared = |mark| {
        let (dialect, name) = text.strip_prefix(mark)?.split_once('.')?;
        Some((dialect.to_owned(), name.to_owned()))
    };
    if let Some((dialect, name)) = declared('#') {
        return Ok(ParamKind::DeclaredAttr(dialect, name));
    }
    if let Some((dialect, name)) = declared('!') {
        return Ok(ParamKind::DeclaredType(dialect, name));
    }
    let unknown = || format!("unknown kind of parameter '{text}'");
    let (word, inside) = match text.strip_suffix(')').and_then(|text| text.split_once('(')) {
        Some((word, inside)) => (word, Some(inside)),
        None => (text, None),
    };
    let int = |signed| {
        let width = inside.and_then(|width| width.parse().ok()).ok_or_else(unknown)?;
        Ok::<_, String>(ParamKind::Int { width, signed })
    };
    let condition = || inside.map_or(Ok(Condition::ANY), Condition::parse);
    Ok(match word {
        "int" => int(true)?,
        "uint" => int(false)?,
        "type" => ParamKind::Type(condition()?),
        "attr" => ParamKind::Attr(condition()?),
        "bool" => ParamKind::Bool,
        "string" => ParamKind::String,
        "float" => ParamKind::Float,
        _ => return Err(unknown()),
    })
}

fn part<T: for<'de> Deserialize<'de>>(value: Value) -> Result<T, String> {
    value.try_into().map_err(|error: toml::de::Error| error.message().to_owned())
}

fn constraints(table: Table) -> Result<Constraints, String> {
    let one = |(name, value): (String, Value)| {
        let text: ConstraintText = part(value).map_err(|error| format!("{name}: {error}"))?;
        let read = |text: &str| Condition::parse(text).map_err(|error| format!("{name}: {error}"));
        let condition = read(&text.is)?;
        // One word is its own class.
        let is_word = matches!(condition, Condition::Plain(_) | Condition::Declared(..));
        let class = match &text.class {
            Some(class) => Some(read(class)?).filter(|class| *class != Condition::ANY),
            None => is_word.then(|| condition.clone()),
        };
        let ConstraintText { summary, only_type, .. } = text;
        let name_too = name.clone();
        let constraint =
            Constraint { name: name_too, summary, condition, class, only_type, property: None };
        Ok((name, Arc::new(constraint)))
    };
    table.into_iter().map(one).collect()
}

fn properties(table: Table) -> Result<Constraints, String> {
    let one = |(name, value): (String, Value)| {
        let property = property(&name, value).map_err(|error| format!("{name}: {error}"))?;
        Ok((name, Arc::new(property)))
    };
    table.into_iter().map(one).collect()
}

fn property(name: &str, value: Value) -> Result<Constraint, String> {
    let PropertyText { summary, kind, is } = part(value)?;
    Ok(Constraint {
        name: name.to_owned(),
        summary,
        condition: is.map_or(Ok(Condition::ANY), |text| Condition::parse(&text))?,
        class: None,
        only_type: None,
        property: Some(Property::parse(&kind)?),
    })
}

fn cases(name: &str, value: Value) -> Result<(Cases, Constraint), String> {
    let text: EnumText = part(value)?;
    let number = |(case, value): (String, Value)| {
        let value = value.as_integer().ok_or_else(|| format!("'{case}' is not a number"))?;
        Ok::<_, String>((case, value))
    };
    let constraint = Constraint {
        name: name.to_owned(),
        summary: text.summary.clone(),
        condition: Condition::Enum(name.to_owned()),
        class: None,
        only_type: Some(format!("i{}", text.width)),
        property: None,
    };
    let cases = Cases {
        name: name.to_owned(),
        cpp: text.cpp,
        summary: text.summary,
        width: text.width,
        cases: text.cases.into_iter().map(number).collect::<Result<_, _>>()?,
        separator: text.separator,
        groups_first: text.groups_first,
        is_attribute: text.is_attribute,
    };
    Ok((cases, constraint))
}

fn op(name: &str, value: Value, known: &Known) -> Result<Shape, String> {
    let text: OpText = part(value)?;
    let types = &known.types;
    let mut attrs = each(text.properties, |name, text| attr_slot(name, text, &known.properties))?;
    attrs.extend(each(text.attributes, |name, text| attr_slot(name, text, &known.attrs))?);
    Ok(Shape {
        summary: text.summary,
        class: text.class.unwrap_or_else(|| camel_case(name) + "Op"),
        operands: each(text.operands, |name, text| slot(name, text, types))?,
        results: each(text.results, |name, text| slot(name, text, types))?,
        attrs,
        regions: each(text.regions, region_slot)?,
        successors: each(text.successors, successor_slot)?,
        rules: text.traits.iter().map(|text| rule(text)).collect::<Result<_, _>>()?,
        format: text.format,
        interfaces: text.interfaces,
        effects: text.effects.iter().map(|text| effect(text)).collect::<Result<_, _>>()?,
        by_hand: text.by_hand.iter().map(|text| by_hand(text)).collect::<Result<_, _>>()?,
    })
}

/// `cond_br` as `CondBr`.
fn camel_case(name: &str) -> String {
    let words = name.split(|c: char| !c.is_ascii_alphanumeric());
    let with_capital = |word: &str| match word.split_at_checked(1) {
        Some((first, rest)) => first.to_ascii_uppercase() + rest,
        None => String::new(),
    };
    words.map(with_capital).collect()
}

/// Reads each `name = "text"` of a table.
fn each<T>(
    table: Table,
    read: impl Fn(String, &str) -> Result<T, String>,
) -> Result<Vec<T>, String> {
    let one = |(name, value): (String, Value)| {
        let text = value.as_str().ok_or_else(|| format!("'{name}' is not a text"))?;
        read(name, text)
    };
    table.into_iter().map(one).collect()
}

fn find(name: &str, constraints: &Constraints) -> Result<Arc<Constraint>, String> {
    constraints.get(name).cloned().ok_or_else(|| format!("no constraint is named '{name}'"))
}

/// Reads `Type`, `Type?`, `Type*` or `Type**(sizes)`.
fn slot(name: String, text: &str, types: &Constraints) -> Result<Slot, String> {
    let (constraint, count) = if let Some((constraint, sizes)) = text.split_once("**") {
        let sizes = sizes.strip_prefix('(').and_then(|sizes| sizes.strip_suffix(')'));
        (constraint, Count::Groups(sizes.ok_or("expected '(sizes)' after '**'")?.to_owned()))
    } else if let Some(constraint) = text.strip_suffix('*') {
        (constraint, Count::Many)
    } else if let Some(constraint) = text.strip_suffix('?') {
        (constraint, Count::Optional)
    } else {
        (text, Count::One)
    };
    Ok(Slot { name, constraint: find(constraint, types)?, count })
}

/// Reads `Attr`, `Attr?` or `Attr = default`.
fn attr_slot(name: String, text: &str, attrs: &Constraints) -> Result<AttrSlot, String> {
    let (constraint, default) = match text.split_once(" = ") {
        Some((constraint, default)) => (constraint, Some(default.to_owned())),
        None => (text, None),
    };
    let optional = constraint.ends_with('?');
    let constraint = find(constraint.trim_end_matches('?'), attrs)?;
    Ok(AttrSlot { name, constraint, optional, default })
}

/// Reads `any`, `1` for one block, `1+` for one or more, or `at most 1`, with `*` after it for any
/// number of regions.
fn region_slot(name: String, text: &str) -> Result<RegionSlot, String> {
    let (blocks, many) = match text.strip_suffix('*') {
        Some(blocks) => (blocks, true),
        None => (text, false),
    };
    let number = |text: &str| {
        text.parse::<usize>().map_err(|_| format!("'{text}' is not a number of blocks"))
    };
    let blocks = if blocks == "any" {
        None
    } else if let Some(least) = blocks.strip_suffix('+') {
        Some((number(least)?, None))
    } else if let Some(most) = blocks.strip_prefix("at most ") {
        Some((0, Some(number(most)?)))
    } else {
        Some((number(blocks)?, Some(number(blocks)?)))
    };
    Ok(RegionSlot { name, blocks, many })
}

/// Reads `any`, `next` or `later`, with a `*` after it for any number of blocks.
fn successor_slot(name: String, text: &str) -> Result<SuccessorSlot, String> {
    let place = match text.trim_end_matches('*') {
        "any" => BlockPlace::Any,
        "next" => BlockPlace::Next,
        "later" => BlockPlace::Later,
        _ => return Err(format!("a successor is 'any', 'next' or 'later', not '{text}'")),
    };
    Ok(SuccessorSlot { name, place, many: text.ends_with('*') })
}

/// Reads `write` or `read source`.
fn effect(text: &str) -> Result<(Effect, Option<String>), String> {
    let (what, of) = match text.split_once(' ') {
        Some((what, of)) => (what, Some(of.to_owned())),
        None => (text, None),
    };
    let what = match what {
        "read" => Effect::Read,
        "write" => Effect::Write,
        "allocate" => Effect::Allocate,
        "free" => Effect::Free,
        _ => return Err(format!("unknown effect '{text}'")),
    };
    Ok((what, of))
}

fn by_hand(text: &str) -> Result<ByHand, String> {
    Ok(match text {
        "verify" => ByHand::Verify,
        "verify_regions" => ByHand::VerifyRegions,
        "syntax" => ByHand::Syntax,
        "fold" => ByHand::Fold,
        "canonicalize" => ByHand::Canonicalize,
        _ => return Err(format!("'{text}' is nothing that is written by hand")),
    })
}

/// Reads a trait, such as `Terminator` or `AllTypesMatch(lhs, rhs)`.
fn rule(text: &str) -> Result<Rule, String> {
    let Some((name, rest)) = text.split_once('(') else {
        let found = Trait::from_name(text);
        return found.map(Rule::Trait).ok_or_else(|| format!("unknown trait '{text}'"));
    };
    let (inside, summary) = rest.rsplit_once(')').ok_or("expected ')' after a trait")?;
    let names: Vec<_> = inside.split(',').map(|name| name.trim().to_owned()).collect();
    match (name, names.as_slice()) {
        ("AllTypesMatch", _) => Ok(Rule::SameTypes(names)),
        ("HasParent", _) => Ok(Rule::Parent(names)),
        ("HasAncestor", _) => Ok(Rule::Ancestor(names)),
        ("SingleBlockImplicitTerminator", [end]) => Ok(Rule::ImplicitEnd(end.clone())),
        ("TypesMatchWith", [from, to, by]) => {
            let summary = summary.trim_start_matches(':').trim().to_owned();
            Ok(Rule::TypesFollow { from: from.clone(), to: to.clone(), by: derived(by)?, summary })
        }
        _ => Err(format!("unknown trait '{text}'")),
    }
}

fn derived(name: &str) -> Result<Derived, String> {
    Ok(match name {
        "element" => Derived::Element,
        "bool_like" => Derived::BoolLike,
        "inputs" => Derived::Inputs,
        "results" => Derived::Results,
        "same" => Derived::Same,
        _ => return Err(format!("unknown way to derive a type: '{name}'")),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    const FILE: &str = r#"
name = "t"
[type_constraint.Int]
summary = "signless integer"
is = "signless"
[attr_constraint.Name]
summary = "string attribute"
is = "string"
[property.Small]
summary = "a small number"
kind = "int(8)"
is = "max(9)"
[enum.Way]
summary = "a way"
cpp = "Way"
width = 32
cases = { up = 0, down = 1 }
[op.go]
operands = { from = "Int", rest = "Int*" }
results = { to = "Int?" }
properties = { size = "Small = 1 : i8" }
attributes = { way = "Way = 0 : i32", name = "Name?" }
regions = { body = "1+*" }
successors = { next = "any" }
traits = ["Terminator", "AllTypesMatch(from, to)"]
"#;

    #[test]
    fn reads_all_parts() {
        let dialect = load(FILE).expect("a right file");
        let def = &dialect.ops[0];
        let shape = def.shape.as_ref().expect("a declared operation");
        assert_eq!((&*def.name, &*shape.class), ("t.go", "GoOp"));
        assert_eq!(def.properties, ["size", "way", "name"]);
        assert!(def.has(Trait::Terminator) && !def.has(Trait::ZeroOperands));
        let names: Vec<_> = shape.operands.iter().map(|slot| (&*slot.name, &slot.count)).collect();
        assert_eq!(names, [("from", &Count::One), ("rest", &Count::Many)]);
        assert_eq!(shape.results[0].count, Count::Optional);
        assert_eq!(shape.attrs[0].default.as_deref(), Some("1 : i8"));
        let kind = Property::Int { width: 8, signed: true };
        assert_eq!(shape.attrs[0].constraint.property, Some(kind));
        assert_eq!(shape.attrs[1].default.as_deref(), Some("0 : i32"));
        assert!(shape.attrs[2].optional);
        let blocks = Some((1, None));
        assert_eq!(shape.regions, [RegionSlot { name: "body".into(), blocks, many: true }]);
        assert_eq!(dialect.enums[0].cases, [("up".to_owned(), 0), ("down".to_owned(), 1)]);
    }

    #[test]
    fn names_what_is_wrong() {
        for (from, to, error) in [
            ("\"Int*\"", "\"Real\"", "op go: no constraint is named 'Real'"),
            ("Terminator", "Fast", "op go: unknown trait 'Fast'"),
            ("\"signless\"", "\"sign\"", "Int: unknown condition 'sign'"),
            ("1+*", "x", "op go: 'x' is not a number of blocks"),
            ("up = 0", "up = 'a'", "enum Way: 'up' is not a number"),
            ("int(8)", "int", "Small: expected '(' before ''"),
            ("\"Small ", "\"Large ", "op go: no constraint is named 'Large'"),
        ] {
            assert!(FILE.contains(from));
            assert_eq!(load(&FILE.replace(from, to)).err().as_deref(), Some(error));
        }
    }
}
