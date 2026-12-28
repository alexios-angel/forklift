//! Writes a Python class for each operation of a dialect that its module in `forklift.dialects` has
//! none for. They go between two lines of that module, so that they can use the classes written by
//! hand, and those can use them.

use std::collections::BTreeMap;
use std::fmt::Write;

use forklift_ir::declare::condition::{Condition, Kind, Measure};
use forklift_ir::declare::{AttrSlot, Count, Rule, Shape, Slot, load};
use forklift_ir::dialect::{OpDef, Trait};

use crate::generate::{shape, snake_case};

/// The line before the classes, and the line after them.
const BEGIN: &str =
    "# From here on forklift-declare wrote the classes, so don't edit them: see its import.sh.\n";
const END: &str = "# That was the last class from forklift-declare.\n";

/// Names that a field can't have: the words of Python, and what every operation has already.
#[rustfmt::skip]
const TAKEN: [&str; 58] = [
    "and", "as", "assert", "async", "await", "break", "class", "continue", "def", "del", "elif",
    "else", "except", "finally", "for", "from", "global", "if", "import", "in", "is", "lambda",
    "nonlocal", "not", "or", "pass", "raise", "return", "try", "while", "with", "yield",
    "attributes", "build", "clone", "create", "detach", "erase", "location", "name", "next_op",
    "operand_types", "operands", "parent", "parent_block", "parent_op", "parent_region", "parse",
    "prev_op", "print", "properties", "regions", "result_types", "results", "successors", "traits",
    "verify", "walk",
];

/// The traits that have a class in Python.
const TRAITS: [(Trait, &str); 11] = [
    (Trait::Commutative, "Commutative()"),
    (Trait::ConstantLike, "ConstantLike()"),
    (Trait::IsolatedFromAbove, "IsolatedFromAbove()"),
    (Trait::NoMemoryEffect, "NoMemoryEffect()"),
    (Trait::NoTerminator, "NoTerminator()"),
    (Trait::Pure, "Pure()"),
    (Trait::RecursiveMemoryEffects, "RecursiveMemoryEffect()"),
    (Trait::RecursivelySpeculatable, "RecursivelySpeculatable()"),
    (Trait::ReturnLike, "ReturnLike()"),
    (Trait::SameOperandsAndResultType, "SameOperandsAndResultType()"),
    (Trait::Terminator, "IsTerminator()"),
];

/// The class for each operation, type and attribute, by its full name.
type Classes<'m> = BTreeMap<&'m str, &'m str>;

/// Writes a module again, with the classes that it lacks.
pub fn generate(declarations: &str, module: &str) -> Result<String, String> {
    let dialect = load(declarations)?;
    let marks =
        module.split_once(BEGIN).and_then(|(before, rest)| Some((before, rest.split_once(END)?.1)));
    let (before, after) = marks.unwrap_or((module, ""));
    let mut classes = classes_in(before);
    classes.extend(classes_in(after));
    let lacks = |op: &&OpDef| !classes.contains_key(&*op.name);
    let missing: Vec<&OpDef> = dialect.ops.iter().filter(lacks).collect();
    if missing.is_empty() {
        return Ok(format!("{before}{after}"));
    }
    if marks.is_none() {
        let names: Vec<_> = missing.iter().map(|op| &*op.name).collect();
        let names = names.join(", ");
        return Err(format!("no class for {names}, and no place for one:\n{BEGIN}{END}"));
    }
    classes.extend(missing.iter().map(|op| (&*op.name, &*shape(op).class)));
    let mut out = format!("{before}{BEGIN}");
    for op in &missing {
        one_class(&mut out, op, &classes).map_err(|error| format!("{}: {error}", op.name))?;
    }
    let names = missing.iter().map(|op| Code::Text(shape(op).class.clone())).collect();
    out.push_str("\n\n");
    Code::List("DECLARED_OPERATIONS = [".into(), names, "]").write(&mut out, 0, "");
    let _ = write!(out, "{END}{after}");
    Ok(out)
}

fn classes_in(module: &str) -> Classes<'_> {
    let mut class = "";
    let mut found = Classes::new();
    for line in module.lines() {
        if let Some(rest) = line.strip_prefix("class ") {
            class = rest.split(['(', '[', ':']).next().unwrap_or(rest);
        } else if let Some(name) = line.strip_prefix("    name = \"") {
            found.insert(name.trim_end_matches('"'), class);
        }
    }
    found
}

/// A piece of Python that is split over more lines if it doesn't fit into one, as `ruff format` does.
enum Code {
    Text(String),
    /// What opens a list, its items, and what closes it.
    List(String, Vec<Code>, &'static str),
}

impl Code {
    fn on_one_line(&self) -> String {
        match self {
            Self::Text(text) => text.clone(),
            Self::List(open, items, close) => {
                let items: Vec<_> = items.iter().map(Self::on_one_line).collect();
                format!("{open}{}{close}", items.join(", "))
            }
        }
    }

    /// Writes it with something after it.
    fn write(&self, out: &mut String, indent: usize, after: &str) {
        let line = self.on_one_line();
        let _ = match self {
            Self::List(open, items, close) if indent + line.len() + after.len() > 100 => {
                let _ = writeln!(out, "{:indent$}{open}", "");
                items.iter().for_each(|item| item.write(out, indent + 4, ","));
                writeln!(out, "{:indent$}{close}{after}", "")
            }
            _ => writeln!(out, "{:indent$}{line}{after}", ""),
        };
    }
}

/// A class, as far as it is put together.
#[derive(Default)]
struct Class {
    /// The lines that say what the operation has.
    fields: Vec<Code>,
    /// The parameters of the constructor that are always needed.
    needed: Vec<Code>,
    /// Those that are given by name. They can be left out if they end with a value.
    named: Vec<Code>,
    /// What the constructor hands on.
    handed_on: Vec<Code>,
}

impl Class {
    /// Adds a line such as `lhs = operand_def(IndexType)`.
    fn field(&mut self, name: &str, function: &str, arguments: Vec<String>) {
        let arguments = arguments.into_iter().map(Code::Text).collect();
        self.fields.push(Code::List(format!("{name} = {function}("), arguments, ")"));
    }

    /// Adds a parameter for one value, for many or for one that can be missing.
    fn parameter(&mut self, name: &str, count: &Count, of: &str) {
        match count {
            Count::One => self.needed.push(Code::Text(format!("{name}: {of}"))),
            Count::Optional => self.named.push(Code::Text(format!("{name}: {of} | None = None"))),
            _ => self.needed.push(Code::Text(format!("{name}: Sequence[{of}]"))),
        }
    }

    /// Hands on `operands=[lhs, rhs]` or the like.
    fn hand_on(&mut self, what: &str, items: Vec<String>) {
        if !items.is_empty() {
            let items = items.into_iter().map(Code::Text).collect();
            self.handed_on.push(Code::List(format!("{what}=["), items, "]"));
        }
    }

    fn operands(&mut self, shape: &Shape, classes: &Classes<'_>) {
        let mut names = Vec::new();
        for slot in &shape.operands {
            let name = field_name(&slot.name, "operand");
            self.field(&name, &function("operand", &slot.count), arguments_for(slot, classes));
            self.parameter(&name, &slot.count, "OperandArg");
            names.push(name);
        }
        self.hand_on("operands", names);
    }

    fn results(&mut self, shape: &Shape, classes: &Classes<'_>) {
        let mut types = Vec::new();
        for slot in &shape.results {
            let name = field_name(&slot.name, "result");
            self.field(&name, &function("result", &slot.count), arguments_for(slot, classes));
            if let Some(operand) = operand_of_same_type(shape, slot) {
                types.push(format!("SSAValue.get({}).type", field_name(operand, "operand")));
                continue;
            }
            let name = type_name(&name, &slot.count);
            self.parameter(&name, &slot.count, "Attribute");
            types.push(name);
        }
        self.hand_on("result_types", types);
    }

    /// Adds what is `attr` or `prop` in the names of xDSL's functions, and gives its name.
    fn attribute(&mut self, slot: &AttrSlot, what: &str, classes: &Classes<'_>) -> String {
        let name = field_name(&slot.name, what);
        let class = python_class(&slot.constraint.condition, true, classes);
        let of = class.as_deref().unwrap_or("Attribute");
        let after = if slot.is_needed() { "" } else { " | None = None" };
        self.named.push(Code::Text(format!("{name}: {of}{after}")));
        let mut arguments: Vec<_> = class.into_iter().collect();
        if name != slot.name {
            arguments.push(format!("{what}_name=\"{}\"", slot.name));
        }
        self.field(&name, &function(what, &count_of(slot)), arguments);
        name
    }

    fn attributes(&mut self, op: &OpDef, classes: &Classes<'_>) {
        let (mut properties, mut others) = (Vec::new(), Vec::new());
        for slot in &shape(op).attrs {
            let is_property = op.properties.contains(&slot.name);
            let (what, items) =
                if is_property { ("prop", &mut properties) } else { ("attr", &mut others) };
            let name = self.attribute(slot, what, classes);
            items.push(Code::Text(format!("\"{}\": {name}", slot.name)));
        }
        for (what, items) in [("properties", properties), ("attributes", others)] {
            if !items.is_empty() {
                self.handed_on.push(Code::List(format!("{what}={{"), items, "}"));
            }
        }
    }

    fn regions_and_successors(&mut self, shape: &Shape) {
        const REGION: &str = "Region | Sequence[Block] | Sequence[Operation]";
        let (mut regions, mut blocks) = (Vec::new(), Vec::new());
        for slot in &shape.regions {
            let name = field_name(&slot.name, "region");
            let has_one_block = slot.blocks == Some((1, Some(1)));
            let arguments = has_one_block.then(|| "\"single_block\"".to_owned());
            let (count, of) =
                if slot.many { (Count::Many, "Region") } else { (Count::One, REGION) };
            self.field(&name, &function("region", &count), arguments.into_iter().collect());
            self.parameter(&name, &count, of);
            regions.push(name);
        }
        for slot in &shape.successors {
            let name = field_name(&slot.name, "successor");
            let count = if slot.many { Count::Many } else { Count::One };
            self.field(&name, &function("successor", &count), Vec::new());
            self.parameter(&name, &count, "Block");
            blocks.push(name);
        }
        self.hand_on("regions", regions);
        self.hand_on("successors", blocks);
    }

    /// Writes the constructor, if there is anything to give it.
    fn constructor(mut self, out: &mut String, adds_end: bool) {
        if self.handed_on.is_empty() {
            return;
        }
        let mut parameters = vec![Code::Text("self".into())];
        parameters.append(&mut self.needed);
        if !self.named.is_empty() {
            parameters.push(Code::Text("*".into()));
            parameters.append(&mut self.named);
        }
        out.push('\n');
        Code::List("def __init__(".into(), parameters, ")").write(out, 4, ":");
        Code::List("super().__init__(".into(), self.handed_on, ")").write(out, 8, "");
        if adds_end {
            out.push_str(
                r"        for trait in self.get_traits_of_type(SingleBlockImplicitTerminator):
            ensure_terminator(self, trait)
",
            );
        }
    }
}

fn one_class(out: &mut String, op: &OpDef, classes: &Classes<'_>) -> Result<(), String> {
    let shape = shape(op);
    let mut letters = shape.summary.trim_end_matches('.').chars();
    let first: String = letters.next().into_iter().flat_map(char::to_uppercase).collect();
    let _ = write!(
        out,
        r#"

@irdl_op_definition
class {}(IRDLOperation):
    """{first}{}."""

    name = "{}"
"#,
        shape.class,
        letters.as_str(),
        op.name,
    );
    let mut class = Class::default();
    class.operands(shape, classes);
    class.results(shape, classes);
    class.attributes(op, classes);
    class.regions_and_successors(shape);
    if !class.fields.is_empty() {
        out.push('\n');
        class.fields.iter().for_each(|field| field.write(out, 4, ""));
    }
    for (has, option) in [
        (shape.has(Trait::OperandSegments), "AttrSizedOperandSegments"),
        (shape.has(Trait::ResultSegments), "AttrSizedResultSegments"),
    ] {
        if has {
            let _ = writeln!(out, "\n    irdl_options = ({option}(as_property=True),)");
        }
    }
    traits(out, shape, classes)?;
    class.constructor(out, shape.rules.iter().any(|rule| matches!(rule, Rule::ImplicitEnd(_))));
    Ok(())
}

/// Writes the traits that Python has a class for.
fn traits(out: &mut String, shape: &Shape, classes: &Classes<'_>) -> Result<(), String> {
    let class = |name: &String| {
        let found = classes.get(&**name).copied();
        found.ok_or_else(|| format!("no class for '{name}', which one of its traits names"))
    };
    let (mut all, mut names_a_class) = (Vec::new(), false);
    for rule in &shape.rules {
        let text = match rule {
            Rule::Trait(of) => match TRAITS.iter().find(|(it, _)| it == of) {
                Some((_, text)) => (*text).to_owned(),
                None => continue,
            },
            Rule::Parent(names) => {
                let names = names.iter().map(class).collect::<Result<Vec<_>, _>>()?;
                names_a_class = true;
                format!("HasParent({})", names.join(", "))
            }
            Rule::ImplicitEnd(name) => {
                names_a_class = true;
                format!("SingleBlockImplicitTerminator({})", class(name)?)
            }
            _ => continue,
        };
        all.push(text);
    }
    if all.is_empty() {
        return Ok(());
    }
    out.push('\n');
    if names_a_class {
        // The class may come later in the module, so it is looked up when it is needed.
        let comma = if all.len() == 1 { "," } else { "" };
        let all = Code::Text(format!("lambda: ({}{comma})", all.join(", ")));
        Code::List("traits = lazy_traits_def(".into(), vec![all], ")").write(out, 4, "");
    } else {
        let all = all.into_iter().map(Code::Text).collect();
        Code::List("traits = traits_def(".into(), all, ")").write(out, 4, "");
    }
    Ok(())
}

/// `lower_bound` for `lowerBound`, and `in_` for `in`. A part without a name is called what it is.
fn field_name(name: &str, what: &str) -> String {
    let name = match name.strip_prefix("unnamed_") {
        Some("0") => what.to_owned(),
        Some(place) => format!("{what}_{place}"),
        None => snake_case(name),
    };
    if TAKEN.contains(&&*name) { name + "_" } else { name }
}

/// `sum_type` for `sum`, and `result_types` for `results_`.
fn type_name(name: &str, count: &Count) -> String {
    let name = name.trim_end_matches('_');
    match count {
        Count::One | Count::Optional => format!("{name}_type"),
        _ if name.len() > 3 => format!("{}_types", name.trim_end_matches('s')),
        _ => format!("{name}_types"),
    }
}

/// The function that defines a part, such as `var_operand_def`.
fn function(what: &str, count: &Count) -> String {
    match count {
        Count::One => format!("{what}_def"),
        Count::Optional => format!("opt_{what}_def"),
        _ => format!("var_{what}_def"),
    }
}

fn count_of(slot: &AttrSlot) -> Count {
    if slot.optional && slot.default.is_none() { Count::Optional } else { Count::One }
}

/// The operand whose type a result always has.
fn operand_of_same_type<'s>(shape: &'s Shape, result: &Slot) -> Option<&'s str> {
    let mut operands = shape.operands.iter().filter(|slot| slot.count == Count::One);
    if result.count != Count::One {
        return None;
    }
    if shape.has(Trait::SameOperandsAndResultType) {
        return operands.next().map(|slot| &*slot.name);
    }
    let same = shape.rules.iter().find_map(|rule| match rule {
        Rule::SameTypes(names) if names.contains(&result.name) => Some(names),
        _ => None,
    })?;
    operands.find(|slot| same.contains(&slot.name)).map(|slot| &*slot.name)
}

fn arguments_for(slot: &Slot, classes: &Classes<'_>) -> Vec<String> {
    python_class(&slot.constraint.condition, false, classes).into_iter().collect()
}

/// The class of the types or attributes for which a condition holds, if there is one for all of them.
fn python_class(condition: &Condition, is_attr: bool, classes: &Classes<'_>) -> Option<String> {
    let class = match condition {
        // The last says the most, as in `array & each(dict)`.
        Condition::All(all) => {
            return all.iter().rev().find_map(|each| python_class(each, is_attr, classes));
        }
        Condition::Declared(dialect, name) => classes.get(&*format!("{dialect}.{name}"))?,
        Condition::Value(of) => return python_class(of, false, classes),
        Condition::Each(of) => match python_class(of, is_attr, classes) {
            Some(item) => return Some(format!("ArrayAttr[{item}]")),
            None => "ArrayAttr",
        },
        Condition::Enum(_) => "IntegerAttr",
        Condition::Number(Measure::Signless | Measure::Width, _) => "IntegerType",
        Condition::Plain(kind) => match kind {
            Kind::Integer if is_attr => "IntegerAttr",
            Kind::Integer | Kind::Signless => "IntegerType",
            Kind::Index => "IndexType",
            Kind::Function => "FunctionType",
            Kind::Vector => "VectorType",
            Kind::RankedTensor => "TensorType",
            Kind::MemRef => "MemRefType",
            Kind::Float if is_attr => "FloatAttr",
            Kind::String => "StringAttr",
            Kind::Unit => "UnitAttr",
            Kind::Bool => "BoolAttr",
            Kind::Dict => "DictionaryAttr",
            Kind::Array => "ArrayAttr",
            Kind::DenseI1 | Kind::DenseI8 | Kind::DenseI16 | Kind::DenseI32 | Kind::DenseI64 => {
                "DenseArrayBase"
            }
            Kind::DenseF32 | Kind::DenseF64 => "DenseArrayBase",
            Kind::Symbol | Kind::FlatSymbol => "SymbolRefAttr",
            Kind::Map => "AffineMapAttr",
            _ => return None,
        },
        _ => return None,
    };
    Some(class.to_owned())
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    use super::*;

    /// The classes in the repository have to be what the declarations give.
    #[test]
    fn classes_are_up_to_date() {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
        let mut seen = 0;
        for dir in std::fs::read_dir(root.join("crates")).expect("a folder of crates").flatten() {
            let name = dir.file_name().to_string_lossy().replace("forklift-", "");
            // Python's `test` dialect is that of xDSL, and not MLIR's.
            if name == "test" {
                continue;
            }
            let module = root.join(format!("python/forklift/dialects/{name}.py"));
            let declarations = dir.path().join(format!("src/{name}.toml"));
            let Ok(declarations) = std::fs::read_to_string(declarations) else { continue };
            let Ok(code) = std::fs::read_to_string(&module) else { continue };
            let wanted = generate(&declarations, &code).expect("right declarations");
            assert!(code == wanted, "{} is out of date: run import.sh", module.display());
            seen += 1;
        }
        assert!(seen > 3);
    }

    #[test]
    fn a_module_without_a_place_is_refused() {
        let declarations = "name = \"toy\"\n\n[op.nop]\nsummary = \"nothing\"\nclass = \"NopOp\"\n";
        let error = generate(declarations, "").expect_err("no place for the class");
        assert!(error.starts_with("no class for toy.nop, and no place for one"), "{error}");
        let module = "class Nop(IRDLOperation):\n    name = \"toy.nop\"\n";
        assert_eq!(generate(declarations, module).as_deref(), Ok(module));
    }

    #[test]
    fn long_lines_are_split() {
        let items = |count| (0..count).map(|_| Code::Text("operand".into())).collect();
        for (count, lines) in [(3, 1), (12, 14)] {
            let mut out = String::new();
            Code::List("operands=[".into(), items(count), "]").write(&mut out, 8, ",");
            assert_eq!(out.lines().count(), lines, "{out}");
        }
    }

    #[test]
    fn names_fit_python() {
        for (from, to) in [
            ("lowerBound", "lower_bound"),
            ("in", "in_"),
            ("results", "results_"),
            ("unnamed_0", "result"),
            ("unnamed_1", "result_1"),
        ] {
            assert_eq!(field_name(from, "result"), to);
        }
        assert_eq!(type_name("results_", &Count::Many), "result_types");
        assert_eq!(type_name("in_", &Count::One), "in_type");
    }
}
