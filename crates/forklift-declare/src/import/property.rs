//! Writes the properties of operations.
//!
//! A record says how a property is kept and printed in C++, but not of which other property it is
//! an array or an optional one. That shows in the C++ type and in the code that prints it.

use std::fmt::Write;

use super::{Importer, name_from, one_line, put, quoted};
use crate::condition::{Part, condition};
use crate::records::Record;

/// The C++ types of numbers, and what they are here.
pub(super) const NUMBERS: [(&str, &str); 11] = [
    ("bool", "bool"),
    ("int8_t", "int(8)"),
    ("int16_t", "int(16)"),
    ("int", "int(32)"),
    ("int32_t", "int(32)"),
    ("int64_t", "int(64)"),
    ("uint8_t", "uint(8)"),
    ("uint16_t", "uint(16)"),
    ("unsigned", "uint(32)"),
    ("uint32_t", "uint(32)"),
    ("uint64_t", "uint(64)"),
];

/// Classes of the `test` dialect that hold a property, and convert it in C++.
const BY_HAND: [&str; 3] = ["MyPropStruct", "PropertiesWithCustomPrint", "VersionedProperties"];

/// What stands between the angle brackets of a C++ template.
pub(super) fn argument<'a>(cpp: &'a str, template: &str) -> Option<&'a str> {
    let cpp = cpp.trim().trim_start_matches("::");
    cpp.strip_prefix(template)?.strip_prefix('<')?.strip_suffix('>')
}

impl Importer<'_> {
    /// Writes a property and gives its name.
    pub(super) fn property(&mut self, record: Record<'_>) -> Result<String, String> {
        let summary = one_line(record.text("summary").unwrap_or(record.name()));
        let mut text = format!("summary = {}\n", quoted(&summary));
        let _ = writeln!(text, "kind = {}", quoted(&self.property_kind(record)?));
        let is = match record.def("enum") {
            Some(cases) => Part::Word(format!("enum({})", self.cases(cases)?)),
            None => condition(record.def("predicate").ok_or("a property without a predicate")?)?,
        };
        if is != Part::Word("any".to_owned()) {
            let _ = writeln!(text, "is = {}", quoted(&is.to_string()));
        }
        if !record.is_anonymous() {
            return put(&mut self.tables.properties, record.name().to_owned(), text);
        }
        // Two properties can have the same summary and be written differently.
        let name = name_from(&summary);
        let second = format!("{name}_2");
        put(&mut self.tables.properties, name, text.clone())
            .or_else(|_| put(&mut self.tables.properties, second, text))
    }
    fn property_kind(&mut self, record: Record<'_>) -> Result<String, String> {
        if let Some(base) = record.def("baseProperty") {
            return self.property_kind(base);
        }
        let printer = one_line(record.text("printer").unwrap_or_default());
        let Some(cases) = record.def("enum") else {
            let cpp = record.text("storageType").unwrap_or_default();
            if record.is_a("IntArrayProp") {
                let item = argument(cpp, "llvm::SmallVector").unwrap_or(cpp);
                return Ok(format!("numbers({})", item.trim_matches(|c: char| !c.is_numeric())));
            }
            return kind(cpp, &printer);
        };
        if printer.contains("printBitEnumQuoted") {
            return Err("a set of bits in quotes isn't supported".to_owned());
        }
        let mut text = format!("enum({})", self.cases(cases)?);
        if let Some(word) = record.text("mnemonic") {
            let _ = write!(text, " named {word}");
        }
        if let Some(form) = record.def("attrForm") {
            let dialect = form.def("dialect").and_then(|dialect| dialect.text("name"));
            let name = dialect.zip(form.text("mnemonic")).ok_or("an attribute without a name")?;
            let word = if record.flag("storeInCustomAttribute") { "in" } else { "or" };
            let _ = write!(text, " {word} {}.{}", name.0, name.1);
        }
        Ok(text)
    }
    /// The text of what is kept for a property that nothing was said about.
    pub(super) fn property_default(&self, record: Record<'_>) -> Result<Option<String>, String> {
        let Some(cpp) = record.text("defaultValue").map(str::trim) else { return Ok(None) };
        let unknown = || format!("the default '{cpp}' isn't known");
        if let Some(cases) = record.def("enum") {
            return self.default(cases, cpp).map(Some);
        }
        let number = |kind: &str| {
            let width = kind.split_once('(')?.1.strip_suffix(')')?;
            cpp.parse::<i64>().ok().map(|number| format!("{number} : i{width}"))
        };
        let storage = record.text("storageType").unwrap_or_default();
        let kind = NUMBERS.iter().find(|(name, _)| *name == storage).map(|(_, kind)| *kind);
        match cpp {
            "std::nullopt" => Ok(Some("[]".to_owned())),
            _ if cpp.starts_with("::llvm::ArrayRef<") && cpp.ends_with(">{}") => {
                Ok(Some("[]".to_owned()))
            }
            "true" | "false" => Ok(Some(cpp.to_owned())),
            _ if cpp.starts_with('"') => Ok(Some(cpp.to_owned())),
            _ => kind.and_then(number).map(Some).ok_or_else(unknown),
        }
    }
}

/// The kind of property for a C++ type and the code that prints it.
fn kind(cpp: &str, printer: &str) -> Result<String, String> {
    let after = |mark: &str| {
        let rest = printer.split_once(mark).map(|(_, rest)| rest.trim());
        rest.ok_or_else(|| format!("the printer of '{cpp}' isn't known"))
    };
    if let Some(of) = argument(cpp, "std::optional") {
        let rest = after("$_printer << \"none\"; return; }")?;
        let (word, rest) = match rest.strip_prefix("$_printer << \"some<\";") {
            Some(rest) => ("some", rest),
            None => ("option", rest),
        };
        return Ok(format!("{word}({})", kind(of, rest)?));
    }
    if let Some(of) = argument(cpp, "llvm::SmallVector") {
        return Ok(format!("list({})", kind(of, after("elemVal) {")?)?));
    }
    if BY_HAND.contains(&cpp) {
        return Ok(format!("by_hand({cpp})"));
    }
    match NUMBERS.iter().find(|(name, _)| *name == cpp) {
        Some(("bool", _)) if printer.contains("\"unit_absent\"") => Ok("unit".to_owned()),
        Some((_, kind)) => Ok((*kind).to_owned()),
        None if cpp == "std::string" => Ok("string".to_owned()),
        None => Err(format!("a property of the C++ type '{cpp}' isn't known")),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finds_what_is_inside() {
        let print = "$_printer.printInteger(elemVal);";
        let list = format!(
            "$_printer << \"[\"; auto elemPrinter = [&](const int64_t& elemVal) {{ {print} }};"
        );
        let none = "[&]() { if (!$_storage.has_value()) { $_printer << \"none\"; return; }";
        let some = format!("{none} $_printer << \"some<\"; {none} $_printer.printInteger(..);");
        for (cpp, printer, wanted) in [
            ("::llvm::SmallVector<int64_t>", &*list, "list(int(64))"),
            ("std::optional<std::optional<uint8_t>>", &some, "some(option(uint(8)))"),
            ("bool", "$_printer << ($_storage ? \"unit\" : \"unit_absent\")", "unit"),
            ("bool", "$_printer << ($_storage ? \"true\" : \"false\")", "bool"),
            ("VersionedProperties", "$_printer << $_storage", "by_hand(VersionedProperties)"),
        ] {
            assert_eq!(kind(cpp, printer).as_deref(), Ok(wanted));
        }
        let error = "a property of the C++ type 'Colour' isn't known";
        assert_eq!(kind("Colour", ""), Err(error.to_owned()));
    }
}
