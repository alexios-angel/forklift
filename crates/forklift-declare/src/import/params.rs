//! Writes the types and attributes that a dialect declares, with their parameters.

use std::fmt::Write;

use super::property::{NUMBERS, argument};
use super::{Importer, belongs, inline, is_left_out, list, one_line, quoted};
use crate::condition::{Part, class_word, is_class};
use crate::records::Record;

/// C++ enums that no record declares. They are kept as their numbers.
const BARE_ENUMS: [&str; 1] = ["::test::TestIntegerType::SignednessSemantics"];

/// The C++ text of a default, and what it is as an attribute.
const DEFAULTS: [(&str, &str); 3] = [
    ("::mlir::NoneType::get($_ctxt)", "none"),
    ("mlir::IntegerType::get($_ctxt, 32)", "i32"),
    ("llvm::APFloat(APFloat::getZero(APFloat::IEEEdouble()))", "0.0 : f64"),
];

impl Importer<'_> {
    /// Writes the types or the attributes that the dialect declares.
    pub(super) fn declared(&mut self, class: &str, kind: &str) -> super::Table {
        let (mut found, records) = (super::Table::new(), self.records);
        for def in records.of_class(class) {
            if let Some(name) = def.text("mnemonic")
                && belongs(def, "dialect", self.dialect)
            {
                self.write(&mut found, kind, name, |importer| importer.param_def(def, name));
            }
        }
        found
    }
    /// Writes a declared type or attribute with its parameters.
    fn param_def(&mut self, def: Record<'_>, name: &str) -> Result<String, String> {
        let summary = one_line(def.text("summary").unwrap_or(name));
        let mut text = format!("summary = {}\n", quoted(&summary));
        let _ = writeln!(text, "record = {}", quoted(def.name()));
        let (mut params, mut types, mut typed_by) = (Vec::new(), Vec::new(), None);
        for (cpp, of, param) in def.params("parameters") {
            let kind = self.param(cpp, of).map_err(|error| format!("{param}: {error}"))?;
            params.push((param.to_owned(), kind));
            types.push((param.to_owned(), cpp.to_owned()));
            if of.is_some_and(|of| of.is_a("AttributeSelfTypeParameter")) {
                typed_by = Some(param);
            }
        }
        inline(&mut text, "params", &params);
        inline(&mut text, "cpp", &types);
        if let Some(param) = typed_by {
            let _ = writeln!(text, "typed_by = {}", quoted(param));
        }
        if let Some(format) = def.text("assemblyFormat") {
            let _ = writeln!(text, "format = {}", quoted(&one_line(format)));
        }
        if def.flag("genMnemonicAlias") {
            text += "alias = true\n";
        }
        list(&mut text, "interfaces", &interfaces(def)?);
        list(&mut text, "by_hand", &by_hand(def));
        Ok(text)
    }
    /// What a parameter is, with `?` if it can be missing or the text of its default.
    fn param(&mut self, cpp: &str, of: Option<Record<'_>>) -> Result<String, String> {
        if let Some(cases) = of.and_then(|of| of.def("enum")) {
            return Ok(format!("enum {}", self.cases(cases)?));
        }
        let kind = self.param_kind(cpp)?;
        let Some(of) = of.filter(|of| of.is_a("AttrOrTypeParameter")) else {
            // A condition on a type or an attribute stands for a parameter as well.
            return match of {
                Some(of) if !of.is_a("AttrOrTypeDef") => {
                    Err("the condition of a parameter isn't checked".to_owned())
                }
                _ => Ok(kind),
            };
        };
        let Some(default) = of.text("defaultValue").map(str::trim) else { return Ok(kind) };
        let is_nothing =
            of.is_a("OptionalParameter") || ["nullptr", "std::nullopt"].contains(&default);
        if of.is_a("OptionalArrayRefParameter") {
            return Ok(format!("{kind} = []"));
        }
        if is_nothing {
            return Ok(format!("{kind}?"));
        }
        if default.parse::<i64>().is_ok() || default.starts_with('"') {
            return Ok(format!("{kind} = {default}"));
        }
        let known = DEFAULTS.iter().find(|(known, _)| *known == default);
        let known = known.ok_or_else(|| format!("the default '{default}' isn't known"))?;
        Ok(format!("{kind} = {}", known.1))
    }
    /// The kind of parameter for a C++ type.
    fn param_kind(&mut self, cpp: &str) -> Result<String, String> {
        if let Some(item) = argument(cpp, "llvm::ArrayRef") {
            return Ok(format!("[{}]", self.param_kind(item)?));
        }
        // The parameter itself says that it is optional.
        let cpp = argument(cpp, "std::optional").unwrap_or(cpp);
        if let Some((_, kind)) = NUMBERS.iter().find(|(name, _)| *name == cpp) {
            return Ok((*kind).to_owned());
        }
        if let Some(cases) = self.records.of_class("EnumInfo").find(|cases| is_class(*cases, cpp)) {
            return Ok(format!("enum {}", self.cases(cases)?));
        }
        if BARE_ENUMS.contains(&cpp) {
            return Ok("uint(32)".to_owned());
        }
        let short = cpp.trim_start_matches("::").trim_start_matches("mlir::");
        match short {
            "llvm::StringRef" | "std::string" => return Ok("string".to_owned()),
            "llvm::APFloat" => return Ok("float".to_owned()),
            "Type" => return Ok("type".to_owned()),
            "Attribute" => return Ok("attr".to_owned()),
            _ => {}
        }
        let is_type = short.ends_with("Type") || short.ends_with("TypeInterface");
        let condition = match class_word(self.records, cpp)? {
            Part::Word(word) => word,
            other => other.to_string(),
        };
        let declared = condition.strip_prefix("is(").and_then(|name| name.strip_suffix(')'));
        let kind = if is_type { "type" } else { "attr" };
        match declared {
            Some(name) if is_left_out(&format!("{kind} {name}")) => {
                Err(format!("the {kind} {name} is left out"))
            }
            Some(name) => Ok(format!("{}{name}", if is_type { '!' } else { '#' })),
            None => Ok(format!("{kind}({condition})")),
        }
    }
}

/// The parts that are C++ code in MLIR.
fn by_hand(def: Record<'_>) -> Vec<String> {
    let parts =
        [("syntax", def.flag("hasCustomAssemblyFormat")), ("verify", def.flag("genVerifyDecl"))];
    parts.iter().filter(|part| part.1).map(|part| part.0.to_owned()).collect()
}

/// The interfaces and traits that a type or an attribute has.
fn interfaces(def: Record<'_>) -> Result<Vec<String>, String> {
    let one = |found: Record<'_>| {
        if found.is_a("PredTrait") {
            return Err("the condition of its parameters isn't checked".to_owned());
        }
        let name = found.text("cppInterfaceName").or(found.text("trait"));
        name.map(str::to_owned).ok_or_else(|| format!("the trait {} isn't known", found.name()))
    };
    def.defs("traits").into_iter().map(one).collect()
}
