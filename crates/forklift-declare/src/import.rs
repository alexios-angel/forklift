//! Writes the declarations of a dialect from its TableGen records.

mod params;
mod property;

use std::collections::BTreeMap;
use std::fmt::Write;

use forklift_ir::dialect::Trait;

use crate::condition::{Part, class_word, condition};
use crate::records::{Record, Records};

/// Traits that change nothing here. `Scalarizable` and the two after it are about how vectors are
/// made, which no pass of ours does. The others only help C++ classes or passes that aren't here.
const WITHOUT_USE: [&str; 7] = [
    "Scalarizable",
    "Vectorizable",
    "Tensorizable",
    "MemRefsNormalizable",
    "HasParallelRegion",
    "DistinctObjectsTrait",
    "InferTypeOpAdaptor",
];

/// What is left out, each with its reason: `op test.multi_way_br: the trait ...`.
const LEFT_OUT: &str = include_str!("import/left_out.txt");

/// Formats that differ from the one in the `.td` file. The C++ class of these operations replaces
/// how `prop-dict` is written.
const FORMATS: [(&str, &str); 2] = [
    ("test.with_nice_properties", "custom<NiceProperties>($prop) attr-dict"),
    ("test.with_versioned_properties", "custom<VersionedProperties>($prop) attr-dict"),
];

/// MLIR's C++ names of traits, where the declarations use the names of the `.td` files.
const TRAITS: [(&str, &str); 10] = [
    ("IsTerminator", "Terminator"),
    ("IsIsolatedFromAbove", "IsolatedFromAbove"),
    ("IsCommutative", "Commutative"),
    ("IsIdempotent", "Idempotent"),
    ("IsInvolution", "Involution"),
    ("HasOnlyGraphRegion", "GraphRegion"),
    ("HasRecursiveMemoryEffects", "RecursiveMemoryEffects"),
    ("RecursivelySpeculatableImplTrait", "RecursivelySpeculatable"),
    ("TokenConsumerTrait", "TokenConsumer"),
    ("TokenProducerTrait", "TokenProducer"),
];

/// How a type follows from another, by the C++ text.
const TRANSFORMS: [(&str, &str); 6] = [
    ("$_self", "same"),
    ("::getI1SameShape($_self)", "bool_like"),
    ("::llvm::cast<FunctionType>($_self).getInputs()", "inputs"),
    ("::llvm::cast<FunctionType>($_self).getResults()", "results"),
    ("::llvm::cast<MemRefType>($_self).getElementType()", "element"),
    ("::llvm::cast<::mlir::VectorType>($_self).getElementType()", "element"),
];

/// Where a block to jump to has to be, by the C++ text.
const PLACES: [(&str, &str); 2] = [
    ("$_self == ($_op).getBlock()->getNextNode()", "next"),
    (
        "[&] { for (::mlir::Block *block = ($_op).getBlock()->getNextNode(); block; block = \
         block->getNextNode()) if (block == $_self) return true; return false; }()",
        "later",
    ),
];

type Table = BTreeMap<String, String>;

/// What the operations of a dialect use, by name.
#[derive(Clone, Default)]
struct Tables {
    types: Table,
    attrs: Table,
    properties: Table,
    enums: Table,
}

struct Importer<'a> {
    records: &'a Records,
    dialect: &'a str,
    tables: Tables,
    errors: Vec<String>,
}

/// Writes the declarations of a dialect.
pub fn import(records: &Records, dialect: &str) -> Result<String, String> {
    let mut importer = Importer { records, dialect, tables: Tables::default(), errors: Vec::new() };
    let ops = importer.ops()?;
    let types = importer.declared("TypeDef", "type");
    let attrs = importer.declared("AttrDef", "attr");
    if !importer.errors.is_empty() {
        return Err(importer.errors.join("\n"));
    }
    let header = format!(
        "# The `{dialect}` dialect of MLIR 23.1.4. forklift-declare wrote this from its TableGen \
         records, so don't\n# edit it: see crates/forklift-declare/import.sh.\n\nname = \
         \"{dialect}\"\n"
    );
    let parts = [
        ("type_constraint", &importer.tables.types),
        ("attr_constraint", &importer.tables.attrs),
        ("property", &importer.tables.properties),
        ("enum", &importer.tables.enums),
        ("type", &types),
        ("attr", &attrs),
        ("op", &ops),
    ];
    Ok(header + &parts.map(|(kind, table)| sections(kind, table)).concat())
}

/// Everything of one kind, as TOML.
fn sections(kind: &str, table: &Table) -> String {
    let one = |(name, text): (&String, &String)| {
        let name = if name.contains('.') { quoted(name) } else { name.clone() };
        format!("\n[{kind}.{name}]\n{text}")
    };
    table.iter().map(one).collect()
}

/// Whether something such as `op test.multi_way_br` is in the list of what is left out.
fn is_left_out(what: &str) -> bool {
    LEFT_OUT.lines().any(|line| line.split_once(": ").is_some_and(|(name, _)| name == what))
}

fn belongs(record: Record<'_>, field: &str, dialect: &str) -> bool {
    record.def(field).and_then(|dialect| dialect.text("name")) == Some(dialect)
}

/// A text as TOML writes it.
fn quoted(text: &str) -> String {
    toml::Value::String(text.to_owned()).to_string()
}

/// `{ a = "x", b = "y" }`, or nothing if there is nothing in it.
fn inline(out: &mut String, key: &str, entries: &[(String, String)]) {
    if entries.is_empty() {
        return;
    }
    let entries: Vec<_> =
        entries.iter().map(|(name, text)| format!("{name} = {}", quoted(text))).collect();
    let _ = writeln!(out, "{key} = {{ {} }}", entries.join(", "));
}

fn list(out: &mut String, key: &str, items: &[String]) {
    if !items.is_empty() {
        let items: Vec<_> = items.iter().map(|item| quoted(item)).collect();
        let _ = writeln!(out, "{key} = [{}]", items.join(", "));
    }
}

/// A text on one line, with single spaces.
fn one_line(text: &str) -> String {
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// A name for something that TableGen gave none: its summary with `_` between the words.
fn name_from(summary: &str) -> String {
    let words = summary.split(|c: char| !c.is_ascii_alphanumeric()).filter(|word| !word.is_empty());
    let name = words.collect::<Vec<_>>().join("_");
    if name.is_empty() { "unnamed".to_owned() } else { name }
}

/// Goes through wrappers such as `Variadic<...>` to the constraint inside.
fn unwrapped<'a>(mut record: Record<'a>, field: &str) -> Record<'a> {
    let is_wrapper = |record: Record<'a>| {
        ["Variadic", "Optional", "VariadicOfVariadic", "OptionalAttr"]
            .iter()
            .chain(&["DefaultValuedAttr", "DefaultValuedOptionalAttr"])
            .any(|class| record.is_a(class))
    };
    while is_wrapper(record)
        && let Some(inner) = record.def(field)
    {
        record = inner;
    }
    record
}

/// Puts a declaration in a table. The same name for something else would be a mistake.
fn put(table: &mut Table, name: String, text: String) -> Result<String, String> {
    match table.get(&name) {
        Some(known) if *known != text => Err(format!("'{name}' stands for two things")),
        _ => {
            table.insert(name.clone(), text);
            Ok(name)
        }
    }
}

/// The type that the `builderCall` of a constraint makes, if it has one.
fn built_type(call: &str) -> Result<Option<String>, String> {
    let call = call.trim();
    if call.is_empty() {
        return Ok(None);
    }
    let unknown = || format!("the type '{call}' isn't known");
    if let Some(args) = call.strip_prefix("$_builder.getIntegerType(") {
        let args = args.strip_suffix(')').ok_or_else(unknown)?;
        let (width, sign) = args.split_once(", /*isSigned=*/").unwrap_or((args, ""));
        let sign = match sign {
            "" => "i",
            "true" => "si",
            "false" => "ui",
            _ => return Err(unknown()),
        };
        return width
            .parse()
            .map(|width: u32| Some(format!("{sign}{width}")))
            .map_err(|_| unknown());
    }
    if let Some(of) = call.strip_prefix("::mlir::ComplexType::get(") {
        let of = built_type(of.strip_suffix(')').ok_or_else(unknown)?)?;
        return of.map(|of| Some(format!("complex<{of}>"))).ok_or_else(unknown);
    }
    // Such as `getF32Type()` and `getType<Float8E4M3FNType>()`.
    let float = call.strip_prefix("$_builder.get").and_then(|rest| {
        let rest = rest.strip_prefix("Type<Float").or(rest.strip_prefix('F'))?;
        rest.strip_suffix("Type>()").or(rest.strip_suffix("Type()"))
    });
    Ok(Some(match (call, float) {
        (_, Some("TF32")) => "tf32".to_owned(),
        (_, Some(kind)) => format!("f{kind}"),
        ("$_builder.getType<BFloat16Type>()", _) => "bf16".to_owned(),
        ("$_builder.getIndexType()", _) => "index".to_owned(),
        ("$_builder.getType<::mlir::NoneType>()", _) => "none".to_owned(),
        ("$_builder.getType<::mlir::TokenType>()", _) => "token".to_owned(),
        ("::mlir::LLVM::LLVMMetadataType::get($_builder.getContext())", _) => {
            "!llvm.metadata".to_owned()
        }
        ("$_builder.getType<::mlir::LLVM::LLVMPointerType>(0)", _) => "!llvm.ptr".to_owned(),
        _ => return Err(unknown()),
    }))
}

impl Importer<'_> {
    /// Writes one thing into a table, unless it is in the list of what is left out. What is wrong
    /// is told for all of them at once.
    fn write(
        &mut self,
        into: &mut Table,
        kind: &str,
        name: &str,
        text: impl FnOnce(&mut Self) -> Result<String, String>,
    ) {
        let what = format!("{kind} {}.{name}", self.dialect);
        let is_left_out = is_left_out(&what);
        // What isn't written leaves nothing in the tables.
        let before = self.tables.clone();
        match text(self) {
            Ok(text) if !is_left_out => {
                into.insert(name.to_owned(), text);
                return;
            }
            Ok(_) => self.errors.push(format!("{what}: it is left out, but it is supported")),
            Err(_) if is_left_out => {}
            Err(error) => self.errors.push(format!("{what}: {error}")),
        }
        self.tables = before;
    }
    /// Writes a constraint and gives its name.
    fn constraint(&mut self, record: Record<'_>, is_type: bool) -> Result<String, String> {
        if record.is_a("EnumAttrInfo") {
            return self.cases(record);
        }
        let predicate = record.def("predicate").ok_or("a constraint without a predicate")?;
        let part = condition(predicate)?;
        let summary = one_line(record.text("summary").unwrap_or_default());
        let mut text = format!("summary = {}\n", quoted(&summary));
        let _ = writeln!(text, "is = {}", quoted(&part.to_string()));
        if let Some(class) = self.class(record, is_type, part)? {
            let _ = writeln!(text, "class = {}", quoted(&class.to_string()));
        }
        let builder = if is_type {
            record.text("builderCall")
        } else {
            record.def("valueType").and_then(|ty| ty.text("builderCall"))
        };
        if let Some(ty) = built_type(builder.unwrap_or_default())? {
            let _ = writeln!(text, "type = {}", quoted(&ty));
        }
        let name =
            if record.is_anonymous() { name_from(&summary) } else { record.name().to_owned() };
        let Tables { types, attrs, .. } = &mut self.tables;
        put(if is_type { types } else { attrs }, name, text)
    }
    /// The C++ class of what a constraint is about, unless the condition says as much.
    fn class(
        &self,
        record: Record<'_>,
        is_type: bool,
        condition: Part,
    ) -> Result<Option<Part>, String> {
        let class = record.text(if is_type { "cppType" } else { "storageType" });
        let class = class_word(self.records, class.unwrap_or("::mlir::Type"))?;
        let said = match condition {
            Part::Word(word) if !word.contains('(') || word.starts_with("is(") => word,
            _ => "any".to_owned(),
        };
        Ok(Some(class).filter(|class| *class != Part::Word(said)))
    }
    /// Writes a set of named numbers and gives its name.
    fn cases(&mut self, record: Record<'_>) -> Result<String, String> {
        let name = record.text("className").ok_or("an enum without a name")?.to_owned();
        let summary = one_line(record.text("summary").unwrap_or_default());
        let mut text = format!("summary = {}\n", quoted(&summary));
        let _ = writeln!(text, "cpp = {}", quoted(record.text("cppType").unwrap_or(&name)));
        let _ = writeln!(text, "width = {}", record.number("bitwidth").unwrap_or(32));
        let cases = record.defs("enumerants").into_iter().map(|case| {
            let shown = case.text("str").unwrap_or_default();
            let is_bare = shown.bytes().all(|byte| byte.is_ascii_alphanumeric() || byte == b'_');
            let shown = if is_bare { shown.to_owned() } else { quoted(shown) };
            format!("{shown} = {}", case.number("value").unwrap_or(0))
        });
        let _ = writeln!(text, "cases = {{ {} }}", cases.collect::<Vec<_>>().join(", "));
        if record.is_a("EnumAttrInfo") {
            text += "is_attribute = true\n";
        }
        if record.is_a("BitEnumBase") {
            let _ = writeln!(text, "separator = {}", quoted(&separator(record)));
            if record.flag("printBitEnumPrimaryGroups") {
                text += "groups_first = true\n";
            }
        }
        put(&mut self.tables.enums, name, text)
    }
    /// The text of an attribute that a missing one stands for, from its C++ text.
    fn default(&self, of: Record<'_>, cpp: &str) -> Result<String, String> {
        let unknown = || format!("the default '{cpp}' isn't known");
        let last = cpp.rsplit("::").next().unwrap_or(cpp);
        match of.text("storageType").map(str::trim) {
            Some("::mlir::StringAttr") if cpp.starts_with('"') => return Ok(cpp.to_owned()),
            Some("::mlir::ArrayAttr") if cpp == "{}" => return Ok("[]".to_owned()),
            _ => {}
        }
        if of.is_a("AttrDef") {
            let dialect = of.def("dialect").and_then(|dialect| dialect.text("name"));
            let name = format!(
                "#{}.{}",
                dialect.ok_or_else(unknown)?,
                of.text("mnemonic").ok_or_else(unknown)?
            );
            let Some(cases) = of.def("enum") else {
                return if cpp == "{}" { Ok(name) } else { Err(unknown()) };
            };
            let case = cases.defs("enumerants").into_iter().find(|case| {
                let is_zero = cpp == "{}" && case.number("value").unwrap_or(0) == 0;
                is_zero || case.text("symbol") == Some(last)
            });
            let case = case.and_then(|case| case.text("str")).ok_or_else(unknown)?;
            return Ok(format!("{name}<{case}>"));
        }
        if of.is_a("EnumInfo") {
            let cases = of.defs("enumerants");
            let case = cases.into_iter().find(|case| case.text("symbol") == Some(last));
            let case = case.ok_or_else(unknown)?.number("value").unwrap_or(0);
            return Ok(format!("{case} : i{}", of.number("bitwidth").unwrap_or(32)));
        }
        let builder = of.def("valueType").and_then(|ty| ty.text("builderCall"));
        match built_type(builder.unwrap_or_default())?.as_deref() {
            Some("i1") if matches!(cpp, "true" | "false") => Ok(cpp.to_owned()),
            Some(ty) if !["i1", "none"].contains(&ty) && cpp.parse::<i64>().is_ok() => {
                Ok(format!("{cpp} : {ty}"))
            }
            // An interface of poison, whose only builtin form is the one of `ub`.
            _ if of.name() == "PoisonAttrInterface" && cpp == "{}" => Ok("#ub.poison".to_owned()),
            _ => Err(unknown()),
        }
    }
}

/// How many values an operand or a result stands for: `*`, `?`, `**(sizes)` or nothing for one.
fn count(record: Record<'_>) -> Result<String, String> {
    if record.is_a("VariadicOfVariadic") {
        let sizes = record.text("segmentAttrName").ok_or("groups without sizes")?;
        return Ok(format!("**({sizes})"));
    }
    let mark = match () {
        () if record.is_a("Variadic") => "*",
        () if record.is_a("Optional") => "?",
        () => "",
    };
    Ok(mark.to_owned())
}

/// What stands between the cases of a set of bits, with the space that is printed after a comma.
fn separator(record: Record<'_>) -> String {
    record.text("separator").unwrap_or(", ").to_owned()
}

/// An operation as it is being written.
#[derive(Default)]
struct OpText {
    operands: Vec<(String, String)>,
    results: Vec<(String, String)>,
    properties: Vec<(String, String)>,
    attrs: Vec<(String, String)>,
    traits: Vec<String>,
    interfaces: Vec<String>,
    effects: Vec<String>,
}

impl Importer<'_> {
    /// Writes all operations.
    fn ops(&mut self) -> Result<Table, String> {
        let (mut ops, records, dialect) = (Table::new(), self.records, self.dialect);
        for op in records.of_class("Op").filter(|op| belongs(*op, "opDialect", dialect)) {
            let name = op.text("opName").ok_or("an operation without a name")?;
            self.write(&mut ops, "op", name, |importer| importer.op(op));
        }
        match ops.is_empty() && self.errors.is_empty() {
            true => Err(format!("no operation belongs to '{dialect}'")),
            false => Ok(ops),
        }
    }
    fn op(&mut self, op: Record<'_>) -> Result<String, String> {
        let mut parts = OpText::default();
        for (field, is_operand) in [("arguments", true), ("results", false)] {
            for (at, (record, name)) in op.args(field).into_iter().enumerate() {
                let name = named(at, name);
                self.argument(record, &name, is_operand, &mut parts)
                    .map_err(|error| format!("{name}: {error}"))?;
            }
        }
        for found in op.defs("traits") {
            self.native_trait(found, &mut parts)?;
        }
        parts.add_token_traits();
        if parts.traits.iter().any(|name| name == "Pure") {
            parts.traits.retain(|name| name != "NoMemoryEffect");
        }
        let own = format!("{}.{}", self.dialect, op.text("opName").unwrap_or_default());
        let format = FORMATS.iter().find(|(name, _)| *name == own).map(|(_, format)| *format);
        parts.write(op, format.or(op.text("assemblyFormat")))
    }
    /// Writes an operand, an attribute or a result.
    fn argument(
        &mut self,
        mut record: Record<'_>,
        name: &str,
        is_operand: bool,
        parts: &mut OpText,
    ) -> Result<(), String> {
        if record.is_a("OpVariable") {
            for effect in record.defs("decorators") {
                parts.effects.push(format!("{} {name}", effect_word(effect)?));
            }
            record = record.def("constraint").ok_or("a decorated argument without a constraint")?;
        }
        if record.is_a("TypeConstraint") {
            let constraint = self.constraint(unwrapped(record, "baseType"), true)?;
            let slots = if is_operand { &mut parts.operands } else { &mut parts.results };
            slots.push((name.to_owned(), constraint + &count(record)?));
            return Ok(());
        }
        if record.is_a("Property") {
            let mut text = self.property(record)?;
            if let Some(default) = self.property_default(record)? {
                let _ = write!(text, " = {default}");
            }
            parts.properties.push((name.to_owned(), text));
            return Ok(());
        }
        if !record.is_a("AttrConstraint") {
            return Err(format!("the argument {} isn't known", record.name()));
        }
        let inner = unwrapped(record, "baseAttr");
        let mut text = self.constraint(inner, false)?;
        if record.flag("isOptional") {
            text.push('?');
        }
        // A unit attribute says all by being there.
        if let Some(cpp) = record.text("defaultValue").filter(|_| !inner.is_a("UnitAttr"))
            && inner.name() != "UnitAttr"
        {
            let _ = write!(text, " = {}", self.default(inner, cpp.trim())?);
        }
        parts.attrs.push((name.to_owned(), text));
        Ok(())
    }
    /// Writes a trait or an interface.
    fn native_trait(&self, found: Record<'_>, parts: &mut OpText) -> Result<(), String> {
        let name = found.name();
        if matches!(name, "Pure" | "NoMemoryEffect") {
            parts.traits.push(name.to_owned());
            return Ok(());
        }
        if found.is_a("PredOpTrait") {
            return type_relation(found).map(|text| parts.traits.push(text));
        }
        if found.is_a("TraitList") {
            let inner = found.defs("traits");
            let ends = |found: &Record<'_>| {
                let name = found.text("trait").unwrap_or_default();
                name.starts_with("SingleBlockImplicitTerminator<")
            };
            let has_end = inner.iter().any(ends);
            let is_said = |found: &Record<'_>| has_end && found.name() == "SingleBlock";
            return inner
                .into_iter()
                .filter(|found| !is_said(found))
                .try_for_each(|found| self.native_trait(found, parts));
        }
        if found.is_a("SideEffectsTraitBase") {
            for effect in found.defs("effects") {
                parts.effects.push(effect_word(effect)?.to_owned());
            }
            return Ok(());
        }
        if let Some(interface) = found.text("cppInterfaceName") {
            parts.interfaces.push(interface.to_owned());
            return Ok(());
        }
        let cpp = found.text("trait").ok_or_else(|| format!("the trait {name} isn't known"))?;
        if WITHOUT_USE.contains(&cpp) || cpp == "AlwaysSpeculatableImplTrait" {
            return Ok(());
        }
        let text = self.trait_text(cpp)?;
        if !parts.traits.contains(&text) {
            parts.traits.push(text);
        }
        Ok(())
    }
    /// A trait as the declarations write it, from its C++ text.
    fn trait_text(&self, cpp: &str) -> Result<String, String> {
        let unknown = || format!("the trait {cpp} isn't known");
        let cpp = cpp.trim_start_matches("::mlir::OpTrait::");
        if let Some((name, rest)) = cpp.split_once('<') {
            let classes = rest.strip_suffix(">::Impl").ok_or_else(unknown)?.split(',');
            let ops: Vec<_> = classes
                .map(|class| self.op_of_class(class).ok_or_else(unknown))
                .collect::<Result<_, _>>()?;
            return Ok(format!("{name}({})", ops.join(", ")));
        }
        let name = TRAITS.iter().find(|(from, _)| *from == cpp).map_or(cpp, |(_, to)| *to);
        if Trait::from_name(name).is_none() {
            return Err(unknown());
        }
        Ok(name.to_owned())
    }
    /// The name of the operation that a C++ class stands for.
    fn op_of_class(&self, class: &str) -> Option<String> {
        let class = class.trim().rsplit("::").next()?;
        let is_class = |op: &Record<'_>| {
            belongs(*op, "opDialect", self.dialect) && class_name(op.name()) == class
        };
        let op = self.records.of_class("Op").find(is_class)?;
        Some(format!("{}.{}", self.dialect, op.text("opName")?))
    }
}

/// The name of an operation's C++ class. The part of the record's name before `_` is a prefix that
/// the class doesn't have.
fn class_name(record: &str) -> &str {
    record.split_once('_').map_or(record, |(_, class)| class)
}

/// Where a block to jump to has to be.
fn block_place(record: Record<'_>) -> Result<&'static str, String> {
    let Some(predicate) = record.def("predicate") else { return Ok("any") };
    let cpp = one_line(predicate.text("predExpr").unwrap_or_default());
    let inside = cpp.strip_prefix('(').and_then(|cpp| cpp.strip_suffix(')'));
    let found = PLACES.iter().find(|(from, _)| inside.is_some_and(|cpp| cpp.trim() == *from));
    found.map(|(_, to)| *to).ok_or_else(|| format!("the place of a block '{cpp}' isn't known"))
}

impl OpText {
    /// Adds the traits of operations that take or give tokens. MLIR's generator does the same.
    fn add_token_traits(&mut self) {
        let is_token = |slot: &(String, String)| slot.1.trim_end_matches(['*', '?']) == "Token";
        let has_token = |slots: &[(String, String)]| slots.iter().any(is_token);
        for (slots, name) in [(&self.operands, "TokenConsumer"), (&self.results, "TokenProducer")] {
            if has_token(slots) && !self.traits.iter().any(|known| known == name) {
                self.traits.push(name.to_owned());
            }
        }
    }
    fn write(self, op: Record<'_>, format: Option<&str>) -> Result<String, String> {
        let summary = one_line(op.text("summary").unwrap_or_default());
        let class = class_name(op.name());
        let mut text = format!("summary = {}\nclass = {}\n", quoted(&summary), quoted(class));
        inline(&mut text, "operands", &self.operands);
        inline(&mut text, "properties", &self.properties);
        inline(&mut text, "attributes", &self.attrs);
        inline(&mut text, "results", &self.results);
        inline(&mut text, "regions", &regions(op)?);
        let successors = op.args("successors").into_iter().map(|(record, name)| {
            let many = if record.is_a("VariadicSuccessor") { "*" } else { "" };
            Ok((name.to_owned(), block_place(record)?.to_owned() + many))
        });
        inline(&mut text, "successors", &successors.collect::<Result<Vec<_>, String>>()?);
        list(&mut text, "traits", &self.traits);
        list(&mut text, "interfaces", &self.interfaces);
        list(&mut text, "effects", &self.effects);
        list(&mut text, "by_hand", &by_hand(op));
        if let Some(format) = format {
            let _ = writeln!(text, "format = {}", quoted(&one_line(format)));
        }
        Ok(text)
    }
}

/// What an effect does to memory.
fn effect_word(effect: Record<'_>) -> Result<&'static str, String> {
    let cpp = effect.text("effect").unwrap_or_default();
    Ok(match cpp.rsplit("::").next().unwrap_or(cpp) {
        "Read" => "read",
        "Write" => "write",
        "Allocate" => "allocate",
        "Free" => "free",
        _ => return Err(format!("the effect {cpp} isn't known")),
    })
}

/// Writes what one type says about another.
fn type_relation(found: Record<'_>) -> Result<String, String> {
    if found.name() == "SameInputOutputTensorDims" {
        return Ok(found.name().to_owned());
    }
    if found.is_a("AllTypesMatch") {
        return Ok(format!("AllTypesMatch({})", found.texts("values").join(", ")));
    }
    if found.is_a("BooleanConditionOrMatchingShape") {
        return Ok("BooleanConditionOrMatchingShape".to_owned());
    }
    let field = |name| found.text(name).unwrap_or_default();
    let cpp = one_line(field("transformer"));
    let by = TRANSFORMS.iter().find(|(from, _)| *from == cpp).map(|(_, to)| *to);
    match by {
        Some(by) if found.is_a("TypesMatchWith") => Ok(format!(
            "TypesMatchWith({}, {}, {by}): {}",
            field("lhs"),
            field("rhs"),
            one_line(field("summary"))
        )),
        _ => Err(format!("the relation '{}' by '{cpp}' isn't known", field("summary"))),
    }
}

/// The name of a part, or one made of its place if it has none.
fn named(at: usize, name: &str) -> String {
    if name.is_empty() { format!("unnamed_{at}") } else { name.to_owned() }
}

fn regions(op: Record<'_>) -> Result<Vec<(String, String)>, String> {
    let one = |(at, (record, name)): (usize, (Record<'_>, &str))| {
        let summary = record.text("summary").unwrap_or_default();
        let number = summary.split(' ').find(|word| word.parse::<u32>().is_ok()).unwrap_or("");
        let blocks = match summary.replace(number, "N").as_str() {
            _ if summary == "any region" => "any".to_owned(),
            "region with N blocks" => number.to_owned(),
            "region with at least N blocks" => format!("{number}+"),
            "region with at most N blocks" => format!("at most {number}"),
            _ => return Err(format!("the region '{summary}' isn't known")),
        };
        let many = if record.is_a("VariadicRegion") { "*" } else { "" };
        Ok((named(at, name), format!("{blocks}{many}")))
    };
    op.args("regions").into_iter().enumerate().map(one).collect()
}

/// The parts that are C++ code in MLIR.
fn by_hand(op: Record<'_>) -> Vec<String> {
    let parts = [
        ("verify", op.flag("hasVerifier")),
        ("verify_regions", op.flag("hasRegionVerifier")),
        ("syntax", op.flag("hasCustomAssemblyFormat")),
        ("fold", op.flag("hasFolder")),
        ("canonicalize", op.flag("hasCanonicalizer") || op.flag("hasCanonicalizeMethod")),
    ];
    parts.iter().filter(|part| part.1).map(|part| part.0.to_owned()).collect()
}
