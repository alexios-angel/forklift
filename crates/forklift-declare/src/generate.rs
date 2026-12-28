//! Writes the Rust side of a dialect's declarations: an enum of its operations, a type for each that
//! gives its parts by name, and a type for each set of named numbers.

use std::fmt::Write;

use forklift_ir::declare::condition::{Condition, Kind};
use forklift_ir::declare::{AttrSlot, Cases, Count, ParamKind, Shape, Slot, load};
use forklift_ir::dialect::{Dialect, OpDef, ParamDef, Trait};

/// Words of Rust that a part of an operation can have as its name. They get a `_`.
const WORDS: [&str; 12] =
    ["const", "dyn", "else", "false", "final", "if", "in", "match", "move", "ref", "true", "type"];

/// Writes the code for the declarations in a TOML file.
pub fn generate(text: &str) -> Result<String, String> {
    let dialect = load(text)?;
    let (name, view) = (&dialect.name, camel_case(&dialect.name));
    let mut out = format!(
        r#"//! The operations of the `{name}` dialect. forklift-declare wrote this from {name}.toml, so don't
//! edit it: see crates/forklift-declare/import.sh.
//!
//! An operation that passed the checks has all its parts. One that didn't can lack one, and
//! asking for it may panic.

#![allow(clippy::too_many_arguments, clippy::too_many_lines)]

use std::any::TypeId;

#[allow(unused_imports)]
use forklift_ir::Context;
#[allow(unused_imports)]
use forklift_ir::body::{{BlockId, OpRef, OpState, RegionId, ValueId}};
#[allow(unused_imports)]
use forklift_ir::data::{{Attr, Type}};
use forklift_ir::declare::load;
use forklift_ir::dialect::Dialect;
use forklift_ir::location::Loc;

/// Reads the declarations.
pub(crate) fn declarations() -> Dialect {{
    let mut dialect = load(include_str!("{name}.toml")).expect("right declarations");
    dialect.view = Some(TypeId::of::<{view}<'static>>());
    dialect
}}
"#
    );
    all_ops(&mut out, &dialect, &view);
    for op in &dialect.ops {
        one_op(&mut out, &dialect, op, &view);
    }
    for cases in &dialect.enums {
        if cases.separator.is_some() {
            flags(&mut out, cases)
        } else {
            numbers(&mut out, cases)
        }
        attr_of_case(&mut out, &dialect, cases);
    }
    Ok(out)
}

pub(crate) fn shape(op: &OpDef) -> &Shape {
    op.shape.as_ref().expect("a loaded declaration has a shape")
}

/// `AddI` for the class `AddIOp`.
fn case(op: &OpDef) -> &str {
    let class = &shape(op).class;
    class.strip_suffix("Op").unwrap_or(class)
}

fn title(op: &OpDef) -> String {
    format!("`{}`: {}.", op.name, shape(op).summary.trim_end_matches('.'))
}

/// Writes the enum of all operations.
fn all_ops(out: &mut String, dialect: &Dialect, view: &str) {
    let _ = write!(
        out,
        r"
/// An operation of the `{}` dialect.
#[derive(Clone, Copy)]
pub enum {view}<'a> {{
",
        dialect.name
    );
    for op in &dialect.ops {
        let _ = writeln!(out, "    /// {}\n    {}({}<'a>),", title(op), case(op), shape(op).class);
    }
    let _ = write!(
        out,
        r"}}

impl<'a> {view}<'a> {{
    /// Sees an operation as one of this dialect, if it is one.
    pub fn view(cx: &Context, op: OpRef<'a>) -> Option<Self> {{
        Some(match cx.place_in(TypeId::of::<{view}<'static>>(), op.name())? {{
"
    );
    for (place, op) in dialect.ops.iter().enumerate() {
        let _ =
            writeln!(out, "            {place} => Self::{}({}(op)),", case(op), shape(op).class);
    }
    out.push_str("            _ => return None,\n        })\n    }\n}\n");
}

/// A part of an operation that has a name, and the function that gives it.
struct Part<'d> {
    name: &'d str,
    /// What the declaration says about it.
    about: &'d str,
    /// What the function takes besides the operation.
    takes: &'static str,
    /// The type that it gives.
    gives: String,
    /// What it does.
    body: String,
}

/// Writes the type of one operation, with a function for each part that has a name.
fn one_op(out: &mut String, dialect: &Dialect, op: &OpDef, view: &str) {
    let shape = shape(op);
    let (title, case, class) = (title(op), case(op), &shape.class);
    let _ = write!(
        out,
        r"
/// {title}
#[derive(Clone, Copy)]
pub struct {class}<'a>(pub OpRef<'a>);

impl<'a> {class}<'a> {{
    /// Sees an operation as this one, if it is one.
    pub fn view(cx: &Context, op: OpRef<'a>) -> Option<Self> {{
        if let Some({view}::{case}(op)) = {view}::view(cx, op) {{ Some(op) }} else {{ None }}
    }}
"
    );
    let operands = values(&shape.operands, "operand", shape.has(Trait::OperandSegments));
    let results = values(&shape.results, "result", shape.has(Trait::ResultSegments));
    let attrs = shape.attrs.iter().map(|slot| attr(dialect, slot));
    let regions: Vec<_> = shape.regions.iter().map(|slot| (&*slot.name, slot.many)).collect();
    let blocks: Vec<_> = shape.successors.iter().map(|slot| (&*slot.name, slot.many)).collect();
    let regions = lists(&regions, "regions", "RegionId");
    let blocks = lists(&blocks, "successors", "BlockId");
    let parts = operands.into_iter().chain(results).chain(attrs).chain(regions).chain(blocks);
    parts.for_each(|part| one_part(out, &part));
    maker(out, op);
    out.push_str("}\n");
}

/// The function that makes an operation, as it is put together: what it takes, and what it does.
struct Maker {
    takes: String,
    body: String,
}

/// Writes the function that makes an operation. It takes all that has no default.
fn maker(out: &mut String, op: &OpDef) {
    let shape = shape(op);
    let body = format!("OpState::new(cx.name(\"{}\"), loc)", op.name);
    let mut maker = Maker { takes: String::new(), body };
    maker.values("operand", "ValueId", &shape.operands, shape.has(Trait::OperandSegments));
    maker.values("result", "Type", &shape.results, shape.has(Trait::ResultSegments));
    for slot in shape.attrs.iter().filter(|slot| slot.is_needed() && slot.default.is_none()) {
        let given = maker.take(&slot.name, "Attr");
        let _ = write!(maker.body, ".set(cx, \"{}\", {given})", slot.name);
    }
    for slot in &shape.successors {
        maker.list("successors", "BlockId", &slot.name, slot.many);
    }
    for slot in &shape.regions {
        maker.list("regions", "RegionId", &slot.name, slot.many);
    }
    let Maker { takes, body } = maker;
    let _ = writeln!(
        out,
        "    /// Makes one. [`OpState::set`] adds what can be left out.\n    \
         pub fn make(cx: &Context, loc: Loc{takes}) -> OpState {{ {body}.with_defaults(cx) }}"
    );
}

impl Maker {
    /// Adds something that the function takes, and gives its name.
    fn take(&mut self, name: &str, ty: &str) -> String {
        let name = match function_name(name) {
            name if ["cx", "loc"].contains(&&*name) => name + "_",
            name => name,
        };
        let _ = write!(self.takes, ", {name}: {ty}");
        name
    }
    /// Adds the operands, or the types of the results.
    fn values(&mut self, what: &str, id: &str, slots: &[Slot], has_sizes: bool) {
        let mut sizes = Vec::new();
        for slot in slots {
            let (ty, given) = match slot.count {
                Count::One => (id.to_owned(), "&[NAME]"),
                Count::Optional => (format!("Option<{id}>"), "NAME.as_slice()"),
                _ => (format!("&[{id}]"), "NAME"),
            };
            let given = given.replace("NAME", &self.take(&slot.name, &ty));
            let is_one = slot.count == Count::One;
            sizes.push(if is_one { "1".to_owned() } else { format!("{given}.len()") });
            let _ = write!(self.body, ".{what}s({given})");
        }
        if has_sizes {
            let _ =
                write!(self.body, ".sizes(cx, \"{what}SegmentSizes\", &[{}])", sizes.join(", "));
        }
    }
    /// Adds a block or a region, or any number of them.
    fn list(&mut self, what: &str, id: &str, name: &str, many: bool) {
        let given = if many {
            self.take(name, &format!("&[{id}]"))
        } else {
            format!("&[{}]", self.take(name, id))
        };
        let _ = write!(self.body, ".{what}({given})");
    }
}

fn one_part(out: &mut String, part: &Part<'_>) {
    let Part { name, about, takes, gives, body } = part;
    if name.starts_with("unnamed_") || name.is_empty() {
        return;
    }
    let about = if about.is_empty() { String::new() } else { format!(": {about}") };
    let function = function_name(name);
    let _ = writeln!(
        out,
        "    /// `{name}`{about}.\n    pub fn {function}(self{takes}) -> {gives} {{ {body} }}"
    );
}

/// The parts that are regions or blocks. `all` is the function that gives all of them.
fn lists<'d>(slots: &[(&'d str, bool)], all: &str, id: &str) -> Vec<Part<'d>> {
    let part = |at: usize| {
        let (many, place) = place_of(slots, at, &format!("self.0.{all}().len()"));
        let (gives, borrow) = if many { (format!("&'a [{id}]"), "&") } else { (id.into(), "") };
        let body = format!("{borrow}self.0.{all}()[{place}]");
        Part { name: slots[at].0, about: "", takes: "", gives, body }
    };
    (0..slots.len()).map(part).collect()
}

/// The place of a part in a list where at most one part stands for any number.
fn place_of(slots: &[(&str, bool)], at: usize, len: &str) -> (bool, String) {
    let after = slots.len() - 1 - at;
    let many = slots[at].1;
    let end = if after == 0 { len.to_owned() } else { format!("{len} - {after}") };
    let place = match (many, slots[..at].iter().any(|slot| slot.1)) {
        (true, _) if after == 0 => format!("{at}.."),
        (true, _) => format!("{at}..{end}"),
        (false, false) => at.to_string(),
        (false, true) => format!("{len} - {}", after + 1),
    };
    (many, place)
}

/// The parts that are operands or results.
fn values<'d>(slots: &'d [Slot], what: &str, has_sizes: bool) -> Vec<Part<'d>> {
    let part = |(at, slot): (usize, &'d Slot)| {
        let (takes, gives, body) = value(slots, at, what, has_sizes);
        Part {
            name: &slot.name,
            about: &slot.constraint.summary,
            takes,
            gives: gives.to_owned(),
            body,
        }
    };
    slots.iter().enumerate().map(part).collect()
}

/// What the function for a name takes and gives, and its body.
fn value(
    slots: &[Slot],
    at: usize,
    what: &str,
    has_sizes: bool,
) -> (&'static str, &'static str, String) {
    const MANY: &str = "impl ExactSizeIterator<Item = ValueId> + Clone + use<'a>";
    let is_open = |slot: &Slot| slot.count != Count::One;
    let (name, len) = (&slots[at].name, format!("self.0.{what}s().len()"));
    // Before the first name that stands for any number, places are fixed.
    if !is_open(&slots[at]) && !slots[..at].iter().any(is_open) {
        return ("", "ValueId", format!("self.0.{what}({at})"));
    }
    if has_sizes || slots.iter().filter(|slot| is_open(slot)).count() > 1 {
        let range = format!("self.0.{what}_range(cx, \"{name}\")");
        let (gives, body) = match slots[at].count {
            Count::One => ("ValueId", format!("self.0.{what}({range}.start)")),
            Count::Optional => {
                ("Option<ValueId>", format!("{range}.next().map(|at| self.0.{what}(at))"))
            }
            _ => (MANY, format!("self.0.{what}s_in({range})")),
        };
        return (", cx: &Context", gives, body);
    }
    let after = slots.len() - 1 - at;
    let (gives, body) = match slots[at].count {
        Count::One => ("ValueId", format!("self.0.{what}({len} - {})", after + 1)),
        Count::Optional => {
            let others = slots.len() - 1;
            ("Option<ValueId>", format!("({len} > {others}).then(|| self.0.{what}({at}))"))
        }
        _ if after == 0 => (MANY, format!("self.0.{what}s_in({at}..{len})")),
        _ => (MANY, format!("self.0.{what}s_in({at}..{len} - {after})")),
    };
    ("", gives, body)
}

/// The part that is an attribute.
fn attr<'d>(dialect: &Dialect, slot: &'d AttrSlot) -> Part<'d> {
    let name = &slot.name;
    let find = format!("self.0.attr(cx, \"{name}\")");
    let case = format!("self.0.case(cx, \"{name}\")");
    let (gives, body) = match &slot.constraint.condition {
        Condition::Plain(Kind::Unit) => ("bool".into(), format!("{find}.is_some()")),
        Condition::Plain(Kind::Bool) => ("bool".into(), format!("{case} == Some(1)")),
        Condition::Plain(Kind::DenseI32 | Kind::DenseI64) => {
            ("Vec<i64>".into(), format!("self.0.ints(cx, \"{name}\")"))
        }
        condition => match cases_of(dialect, condition) {
            Some(cases) => {
                let class = camel_case(&cases.name);
                if cases.separator.is_some() {
                    let body = format!("{class}({case}.unwrap_or(0))");
                    (class, body)
                } else {
                    (format!("Option<{class}>"), format!("{case}.and_then({class}::from_number)"))
                }
            }
            None => ("Option<Attr>".into(), find),
        },
    };
    Part { name, about: &slot.constraint.summary, takes: ", cx: &Context", gives, body }
}

/// The named numbers that an attribute holds one of, alone or as its only parameter.
fn cases_of<'d>(dialect: &'d Dialect, condition: &Condition) -> Option<&'d Cases> {
    let name = match condition {
        Condition::Enum(name) => name,
        Condition::Declared(of, name) if *of == dialect.name => {
            let def = dialect.attrs.iter().find(|def| def.name == *name)?;
            let [param] = &def.params[..] else { return None };
            let ParamKind::Case(name) = &param.kind else { return None };
            name
        }
        _ => return None,
    };
    dialect.enums.iter().find(|cases| cases.name == *name)
}

/// Writes an enum for numbers of which there is one at a time.
fn numbers(out: &mut String, cases: &Cases) {
    let class = camel_case(&cases.name);
    let _ = write!(
        out,
        r"
/// One of the numbers of `{}`.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum {class} {{
",
        cases.name
    );
    for (name, number) in &cases.cases {
        let _ = writeln!(out, "    /// `{name}`\n    {} = {number},", camel_case(name));
    }
    let _ = write!(
        out,
        r"}}

impl {class} {{
    /// The case with this number.
    pub fn from_number(number: i64) -> Option<Self> {{
        Some(match number {{
"
    );
    for (name, number) in &cases.cases {
        let _ = writeln!(out, "            {number} => Self::{},", camel_case(name));
    }
    out.push_str("            _ => return None,\n        })\n    }\n}\n");
}

/// Writes a type for numbers that are given together.
fn flags(out: &mut String, cases: &Cases) {
    let class = camel_case(&cases.name);
    let _ = write!(
        out,
        r"
/// Any of the bits of `{}`.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct {class}(pub i64);

impl {class} {{
",
        cases.name
    );
    for (name, number) in &cases.cases {
        let constant = name.to_ascii_uppercase();
        let _ = writeln!(out, "    /// `{name}`\n    pub const {constant}: Self = Self({number});");
    }
    out.push_str(
        r"    /// Whether all bits of another are in this one.
    pub fn has(self, other: Self) -> bool { self.0 & other.0 == other.0 }
}
",
    );
}

/// Writes the function that gives the attribute for named numbers.
fn attr_of_case(out: &mut String, dialect: &Dialect, cases: &Cases) {
    let class = camel_case(&cases.name);
    let number = if cases.separator.is_some() { "self.0" } else { "self as i64" };
    let of_this = |def: &&ParamDef| {
        matches!(&def.params[..], [param]
            if matches!(&param.kind, ParamKind::Case(name) if *name == cases.name))
    };
    let body = match dialect.attrs.iter().find(of_this) {
        Some(def) => format!("cx.case_attr(\"{}\", \"{}\", {number})", dialect.name, def.name),
        None => format!("cx.int(cx.int_type({}), {number})", cases.width),
    };
    let _ = write!(
        out,
        r"
impl {class} {{
    /// The attribute for it.
    pub fn attr(self, cx: &Context) -> Attr {{ {body} }}
}}
"
    );
}

/// `lowerBound` as `lower_bound`.
pub(crate) fn snake_case(name: &str) -> String {
    let letters: Vec<char> = name.chars().collect();
    let mut out = String::new();
    for (at, letter) in letters.iter().enumerate() {
        let after_small = at > 0 && !letters[at - 1].is_ascii_uppercase() && letters[at - 1] != '_';
        let before_small = letters.get(at + 1).is_some_and(char::is_ascii_lowercase);
        let begins_word = after_small || at > 0 && letters[at - 1] != '_' && before_small;
        if letter.is_ascii_uppercase() && begins_word {
            out.push('_');
        }
        out.push(letter.to_ascii_lowercase());
    }
    out
}

fn function_name(name: &str) -> String {
    let name = snake_case(name);
    if WORDS.contains(&&*name) { name + "_" } else { name }
}

/// `to_nearest_even` as `ToNearestEven`.
fn camel_case(name: &str) -> String {
    let with_capital = |word: &str| match word.split_at_checked(1) {
        Some((first, rest)) => first.to_ascii_uppercase() + rest,
        None => String::new(),
    };
    name.split(['_', '.']).map(with_capital).collect()
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    use super::*;

    /// The code in the repository has to be what the declarations next to it give.
    #[test]
    fn code_is_up_to_date() {
        let crates = Path::new(env!("CARGO_MANIFEST_DIR")).parent().expect("a folder of crates");
        let mut seen = 0;
        for dir in std::fs::read_dir(crates).expect("a folder of crates").flatten() {
            let name = dir.file_name().to_string_lossy().replace("forklift-", "");
            let (from, to) = (format!("src/{name}.toml"), dir.path().join("src/ops.rs"));
            let Ok(declarations) = std::fs::read_to_string(dir.path().join(from)) else { continue };
            // The `test` dialect has none.
            let Ok(code) = std::fs::read_to_string(&to) else { continue };
            let wanted = generate(&declarations).expect("right declarations");
            assert!(code == wanted, "{} is out of date: run import.sh", to.display());
            seen += 1;
        }
        assert!(seen > 3);
    }

    #[test]
    fn names_fit_rust() {
        for (from, to) in [
            ("lowerBound", "lower_bound"),
            ("CConv", "c_conv"),
            ("isHTMLName", "is_html_name"),
            ("some_Name", "some_name"),
            ("aBCd", "a_b_cd"),
            ("lastID", "last_id"),
            ("in", "in_"),
            ("sym_name", "sym_name"),
        ] {
            assert_eq!(function_name(from), to);
        }
        assert_eq!(camel_case("to_nearest_even"), "ToNearestEven");
    }
}
