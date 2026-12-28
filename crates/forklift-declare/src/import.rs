//! Writes the declarations of a dialect from its TableGen records.

use std::collections::BTreeMap;
use std::fmt::Write;

use forklift_ir::dialect::Trait;

use crate::condition::{Part, class_word, condition};
use crate::records::{Record, Records};

/// Traits that change nothing here. `Scalarizable` and the two after it are about how vectors are
/// made, which no pass of ours does. The others only help C++ classes or passes that aren't here.
const WITHOUT_USE: [&str; 6] = [
    "Scalarizable",
    "Vectorizable",
    "Tensorizable",
    "MemRefsNormalizable",
    "HasParallelRegion",
    "DistinctObjectsTrait",
];

/// MLIR's C++ names of traits, where the declarations use the names of the `.td` files.
const TRAITS: [(&str, &str); 9] = [
    ("IsTerminator", "Terminator"),
    ("IsIsolatedFromAbove", "IsolatedFromAbove"),
    ("IsCommutative", "Commutative"),
    ("IsIdempotent", "Idempotent"),
    ("IsInvolution", "Involution"),
    ("HasOnlyGraphRegion", "GraphRegion"),
    ("HasRecursiveMemoryEffects", "RecursiveMemoryEffects"),
    ("InferTypeOpAdaptor", "InferTypeOpInterface"),
    ("RecursivelySpeculatableImplTrait", "RecursivelySpeculatable"),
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

type Table = BTreeMap<String, String>;

/// What the operations of a dialect use, by name.
struct Importer<'a> {
    records: &'a Records,
    dialect: &'a str,
    types: Table,
    attrs: Table,
    enums: Table,
}

/// Writes the declarations of a dialect.
pub fn import(records: &Records, dialect: &str) -> Result<String, String> {
    let (types, attrs, enums) = (Table::new(), Table::new(), Table::new());
    let mut importer = Importer { records, dialect, types, attrs, enums };
    let ops = importer.ops()?;
    let params = importer.params()?;
    let mut out = format!(
        "# The `{dialect}` dialect of MLIR 23.1.4. forklift-declare wrote this from its TableGen \
         records, so don't\n# edit it: see crates/forklift-declare/import.sh.\n\nname = \
         \"{dialect}\"\n"
    );
    let mut write = |kind: &str, table: &Table| {
        for (name, text) in table {
            let name = if name.contains('.') { quoted(name) } else { name.clone() };
            let _ = write!(out, "\n[{kind}.{name}]\n{text}");
        }
    };
    write("type_constraint", &importer.types);
    write("attr_constraint", &importer.attrs);
    write("enum", &importer.enums);
    write("attr", &params);
    write("op", &ops);
    Ok(out)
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
    words.collect::<Vec<_>>().join("_")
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
        let class = record.text(if is_type { "cppType" } else { "storageType" });
        let class = class_word(self.records, class.unwrap_or("::mlir::Type"))?;
        let is_word =
            matches!(part, Part::Word(ref word) if !word.contains('(') || word.starts_with("is("));
        let default = if is_word { part } else { Part::Word("any".to_owned()) };
        if class != default {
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
        put(if is_type { &mut self.types } else { &mut self.attrs }, name, text)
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
        if record.is_a("BitEnumBase") {
            let _ = writeln!(text, "separator = {}", quoted(&separator(record)));
            if record.flag("printBitEnumPrimaryGroups") {
                text += "groups_first = true\n";
            }
        }
        put(&mut self.enums, name, text)
    }
    /// The text of an attribute that a missing one stands for, from its C++ text.
    fn default(&self, of: Record<'_>, cpp: &str) -> Result<String, String> {
        let unknown = || format!("the default '{cpp}' isn't known");
        let last = cpp.rsplit("::").next().unwrap_or(cpp);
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
        if of.is_a("EnumAttrInfo") {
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
    /// Writes the attributes that the dialect declares.
    fn params(&mut self) -> Result<Table, String> {
        let mut params = Table::new();
        let (records, dialect) = (self.records, self.dialect);
        for def in records.of_class("AttrDef").filter(|def| belongs(*def, "dialect", dialect)) {
            self.param_def(def, &mut params)?;
        }
        Ok(params)
    }
    /// Writes a declared attribute with its parameters.
    fn param_def(&mut self, def: Record<'_>, into: &mut Table) -> Result<(), String> {
        let Some(name) = def.text("mnemonic") else { return Ok(()) };
        let mut text =
            format!("summary = {}\n", quoted(&one_line(def.text("summary").unwrap_or(name))));
        let _ = writeln!(text, "record = {}", quoted(def.name()));
        let (mut params, mut types) = (Vec::new(), Vec::new());
        for (param, param_name) in def.args("parameters") {
            let cpp = param.text("cppType").unwrap_or_default();
            let of = param
                .def("enum")
                .ok_or_else(|| format!("{name}: a parameter of type '{cpp}' isn't known"))?;
            params.push((param_name.to_owned(), format!("enum {}", self.cases(of)?)));
            types.push((param_name.to_owned(), cpp.to_owned()));
        }
        inline(&mut text, "params", &params);
        inline(&mut text, "cpp", &types);
        if let Some(format) = def.text("assemblyFormat") {
            let _ = writeln!(text, "format = {}", quoted(&one_line(format)));
        }
        let interfaces: Vec<_> = def
            .defs("traits")
            .iter()
            .filter_map(|found| found.text("cppInterfaceName"))
            .map(str::to_owned)
            .collect();
        list(&mut text, "interfaces", &interfaces);
        into.insert(name.to_owned(), text);
        Ok(())
    }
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
    attrs: Vec<(String, String)>,
    traits: Vec<String>,
    interfaces: Vec<String>,
    effects: Vec<String>,
}

impl Importer<'_> {
    /// Writes all operations. What isn't known is told for all of them at once.
    fn ops(&mut self) -> Result<Table, String> {
        let (mut ops, mut errors) = (Table::new(), Vec::new());
        let (records, dialect) = (self.records, self.dialect);
        for op in records.of_class("Op").filter(|op| belongs(*op, "opDialect", dialect)) {
            let name = op.text("opName").ok_or("an operation without a name")?.to_owned();
            match self.op(op) {
                Ok(text) => drop(ops.insert(name, text)),
                Err(error) => errors.push(format!("{dialect}.{name}: {error}")),
            }
        }
        match errors.is_empty() {
            true if ops.is_empty() => Err(format!("no operation belongs to '{dialect}'")),
            true => Ok(ops),
            false => Err(errors.join("\n")),
        }
    }
    fn op(&mut self, op: Record<'_>) -> Result<String, String> {
        let mut parts = OpText::default();
        for (field, is_operand) in [("arguments", true), ("results", false)] {
            for (at, (record, name)) in op.args(field).into_iter().enumerate() {
                let name = if name.is_empty() { format!("unnamed_{at}") } else { name.to_owned() };
                self.argument(record, &name, is_operand, &mut parts)
                    .map_err(|error| format!("{name}: {error}"))?;
            }
        }
        for found in op.defs("traits") {
            self.native_trait(found, &mut parts)?;
        }
        if parts.traits.iter().any(|name| name == "Pure") {
            parts.traits.retain(|name| name != "NoMemoryEffect");
        }
        parts.write(op)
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
            let count = if record.is_a("VariadicOfVariadic") {
                let sizes = record.text("segmentAttrName").ok_or("groups without sizes")?;
                format!("**({sizes})")
            } else if record.is_a("Variadic") {
                "*".to_owned()
            } else if record.is_a("Optional") {
                "?".to_owned()
            } else {
                String::new()
            };
            let constraint = self.constraint(unwrapped(record, "baseType"), true)?;
            let slots = if is_operand { &mut parts.operands } else { &mut parts.results };
            slots.push((name.to_owned(), format!("{constraint}{count}")));
            return Ok(());
        }
        if !record.is_a("AttrConstraint") || record.is_a("Property") {
            return Err(format!("properties such as {} aren't supported", record.name()));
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

impl OpText {
    fn write(self, op: Record<'_>) -> Result<String, String> {
        let summary = one_line(op.text("summary").unwrap_or_default());
        let class = class_name(op.name());
        let mut text = format!("summary = {}\nclass = {}\n", quoted(&summary), quoted(class));
        inline(&mut text, "operands", &self.operands);
        inline(&mut text, "attributes", &self.attrs);
        inline(&mut text, "results", &self.results);
        inline(&mut text, "regions", &regions(op)?);
        let successors = op.args("successors").into_iter().map(|(record, name)| {
            let many = if record.is_a("VariadicSuccessor") { "any*" } else { "any" };
            (name.to_owned(), many.to_owned())
        });
        inline(&mut text, "successors", &successors.collect::<Vec<_>>());
        list(&mut text, "traits", &self.traits);
        list(&mut text, "interfaces", &self.interfaces);
        list(&mut text, "effects", &self.effects);
        list(&mut text, "by_hand", &by_hand(op));
        if let Some(format) = op.text("assemblyFormat") {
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

fn regions(op: Record<'_>) -> Result<Vec<(String, String)>, String> {
    let one = |(record, name): (Record<'_>, &str)| {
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
        Ok((name.to_owned(), format!("{blocks}{many}")))
    };
    op.args("regions").into_iter().map(one).collect()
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
