//! Turns TableGen's predicates, which are C++, into conditions of declarations.
//!
//! There is a finite number of C++ texts in MLIR's `.td` files, and each is listed here. The
//! importer stops at one that isn't.

use std::fmt;

use regex::Regex;

use crate::records::{Record, Records};

/// A condition that can still be simplified.
#[derive(Clone, PartialEq, Debug)]
pub enum Part {
    Word(String),
    Not(Box<Part>),
    All(Vec<Part>),
    OneOf(Vec<Part>),
    /// `element(...)`, `each(...)` or `value(...)`
    Inside(&'static str, Box<Part>),
}

impl Part {
    fn word(text: impl Into<String>) -> Self {
        Self::Word(text.into())
    }
    fn is_any(&self) -> bool {
        *self == Self::word("any")
    }
    /// All of the parts, without those that say nothing or say it twice.
    fn all(parts: Vec<Self>) -> Self {
        let mut kept = Self::flat(parts, true);
        kept.retain(|part| !part.is_any());
        match kept.len() {
            0 => Self::word("any"),
            1 => kept.remove(0),
            _ => Self::All(kept),
        }
    }
    fn one_of(parts: Vec<Self>) -> Self {
        let mut kept = Self::flat(parts, false);
        if kept.len() == 1 { kept.remove(0) } else { Self::OneOf(kept) }
    }
    /// The parts, each once. One that is a list of the same kind gives its own parts.
    fn flat(parts: Vec<Self>, all: bool) -> Vec<Self> {
        let own = |part| match part {
            Self::All(inner) if all => inner,
            Self::OneOf(inner) if !all => inner,
            other => vec![other],
        };
        let mut kept = Vec::new();
        for part in parts.into_iter().flat_map(own) {
            if !kept.contains(&part) {
                kept.push(part);
            }
        }
        kept
    }
    fn inside(kind: &'static str, inner: Self) -> Self {
        // Every type attribute has a type in it.
        if kind == "value" && inner.is_any() { inner } else { Self::Inside(kind, Box::new(inner)) }
    }
    /// How tight it binds: `!` before `&` before `|`.
    fn level(&self) -> u8 {
        match self {
            Self::OneOf(_) => 0,
            Self::All(_) => 1,
            _ => 2,
        }
    }
}

impl fmt::Display for Part {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let one = |part: &Self| match part.level() > self.level() {
            true => part.to_string(),
            false => format!("({part})"),
        };
        let list = |parts: &[Self], sign| parts.iter().map(one).collect::<Vec<_>>().join(sign);
        match self {
            Self::Word(word) => f.write_str(word),
            Self::Not(inner) if inner.level() == 2 => write!(f, "!{inner}"),
            Self::Not(inner) => write!(f, "!({inner})"),
            Self::All(parts) => f.write_str(&list(parts, " & ")),
            Self::OneOf(parts) => f.write_str(&list(parts, " | ")),
            Self::Inside(kind, inner) => write!(f, "{kind}({inner})"),
        }
    }
}

/// The words for C++ classes of builtin types and attributes.
const CLASSES: [(&str, &str); 42] = [
    ("Type", "any"),
    ("Attribute", "any"),
    ("TokenType", "token"),
    ("NoneType", "none"),
    ("IndexType", "index"),
    ("IntegerType", "integer"),
    ("FloatType", "float"),
    ("ComplexType", "complex"),
    ("TupleType", "tuple"),
    ("FunctionType", "function"),
    ("VectorType", "vector"),
    ("TensorType", "tensor"),
    ("RankedTensorType", "ranked_tensor"),
    ("UnrankedTensorType", "unranked_tensor"),
    ("MemRefType", "memref"),
    ("UnrankedMemRefType", "unranked_memref"),
    ("BaseMemRefType", "memref | unranked_memref"),
    ("ShapedType", "shaped"),
    ("StringAttr", "string"),
    ("UnitAttr", "unit"),
    ("BoolAttr", "bool"),
    ("IntegerAttr", "integer"),
    ("FloatAttr", "float"),
    ("DictionaryAttr", "dict"),
    ("ArrayAttr", "array"),
    ("DenseBoolArrayAttr", "bools"),
    ("DenseI8ArrayAttr", "i8s"),
    ("DenseI16ArrayAttr", "i16s"),
    ("DenseI32ArrayAttr", "i32s"),
    ("DenseI64ArrayAttr", "i64s"),
    ("DenseF32ArrayAttr", "f32s"),
    ("DenseF64ArrayAttr", "f64s"),
    ("ElementsAttr", "elements"),
    ("DenseElementsAttr", "elements"),
    ("DenseIntElementsAttr", "int_elements"),
    ("DenseFPElementsAttr", "float_elements"),
    ("SymbolRefAttr", "symbol"),
    ("FlatSymbolRefAttr", "flat_symbol"),
    ("TypeAttr", "type_attr"),
    ("AffineMapAttr", "map"),
    ("TypedAttr", "typed"),
    ("LocationAttr", "location"),
];

/// C++ texts with a number or without, and the words for them. `$` stands for the subject.
const TEXTS: [(&str, &str); 27] = [
    ("true", "any"),
    ("$.isSignlessInteger()", "signless"),
    ("$.isSignlessInteger(N)", "signless(N)"),
    ("$.isSignedInteger()", "signed"),
    ("$.isSignedInteger(N)", "signed & width(N)"),
    ("$.isUnsignedInteger()", "unsigned"),
    ("$.isUnsignedInteger(N)", "unsigned & width(N)"),
    ("$.isInteger(N)", "width(N)"),
    ("$.isSignlessIntOrIndex()", "signless | index"),
    ("$.isSignlessIntOrIndexOrFloat()", "signless | index | float"),
    ("$.isSignlessIntOrFloat()", "signless | float"),
    ("$.hasTrait<::mlir::ValueSemantics>()", "value_semantics"),
    ("::llvm::cast<::mlir::ShapedType>($).hasRank()", "ranked"),
    ("::llvm::cast<::mlir::ShapedType>($).hasStaticShape()", "static_shape"),
    ("::llvm::cast<::mlir::ShapedType>($).getRank() == N", "rank(N)"),
    ("::llvm::cast<::mlir::ShapedType>($).getRank() >= N", "least_rank(N)"),
    ("::llvm::cast<::mlir::MemRefType>($).isStrided()", "strided"),
    ("::llvm::cast<::mlir::IntegerAttr>($).getType().isSignlessInteger(N)", "signless(N)"),
    ("::llvm::cast<::mlir::IntegerAttr>($).getType().isInteger(N)", "width(N)"),
    ("::llvm::isa<::mlir::IndexType>(::llvm::cast<::mlir::IntegerAttr>($).getType())", "index"),
    ("::llvm::cast<::mlir::IntegerAttr>($).getValue().isStrictlyPositive()", "positive"),
    ("::llvm::cast<::mlir::IntegerAttr>($).getValue().isNegative()", "max(-1)"),
    ("::llvm::cast<::mlir::IntegerAttr>($).getValue().isPowerOf2()", "power_of_two"),
    ("::llvm::cast<::mlir::IntegerAttr>($).getInt() >= N", "min(N)"),
    ("::llvm::cast<::mlir::IntegerAttr>($).getInt() <= N", "max(N)"),
    ("::llvm::cast<::mlir::ArrayAttr>($).size() == N", "count(N)"),
    ("::mlir::LLVM::isCompatibleOuterType($)", "compatible"),
];

/// The condition for a predicate, or the C++ text that isn't known.
pub fn condition(predicate: Record<'_>) -> Result<Part, String> {
    let children = || predicate.defs("children").into_iter().map(condition);
    let Some(kind) = predicate.def("kind") else {
        let text = predicate.text("predExpr").ok_or("a predicate without a text")?;
        return leaf(predicate.records(), text);
    };
    let only = || {
        let first = predicate.defs("children").into_iter().next();
        first.ok_or_else(|| "a predicate without parts".to_owned()).and_then(condition)
    };
    match kind.name() {
        "PredCombinerAnd" => Ok(Part::all(children().collect::<Result<_, _>>()?)),
        "PredCombinerOr" => Ok(Part::one_of(children().collect::<Result<_, _>>()?)),
        "PredCombinerNot" => only().map(|inner| Part::Not(Box::new(inner))),
        "PredCombinerSubstLeaves" => {
            let to = predicate.text("replacement").unwrap_or_default();
            // What wraps the subject; `elementType` and `attr` are named by the predicate around.
            let kind = match to {
                "elementType" | "attr" => return only(),
                _ if to.ends_with("::mlir::TypeAttr>($_self).getValue()") => "value",
                _ if to.ends_with(">($_self).getElementType()") => "element",
                _ => return Err(format!("the predicate is about '{to}'")),
            };
            only().map(|inner| Part::inside(kind, inner))
        }
        "PredCombinerConcat" => {
            let prefix = predicate.text("prefix").unwrap_or_default();
            let suffix = predicate.text("suffix").unwrap_or_default();
            let kind = if suffix.contains("ShapedType>($_self).getElementType()") {
                "element"
            } else if prefix.starts_with("::llvm::all_of(::llvm::cast<::mlir::ArrayAttr>($_self)") {
                "each"
            } else {
                return Err(format!("the predicate is put in '{prefix}...{suffix}'"));
            };
            only().map(|inner| Part::inside(kind, inner))
        }
        other => Err(format!("a predicate of kind {other}")),
    }
}

/// The condition for a C++ expression.
fn leaf(records: &Records, text: &str) -> Result<Part, String> {
    let mut text = text.trim();
    while let Some(inner) = text.strip_prefix('(').and_then(|rest| rest.strip_suffix(')')) {
        text = inner.trim();
    }
    if let Some(inner) = text.strip_prefix('!') {
        return leaf(records, inner).map(|inner| Part::Not(Box::new(inner)));
    }
    let isa = Regex::new(r"^::llvm::isa<(.+?)>\((.+)\)$").map_err(|error| error.to_string())?;
    if let Some(found) = isa.captures(text) {
        let kind = match &found[2] {
            "$_self" => None,
            "::llvm::cast<::mlir::TypeAttr>($_self).getValue()" => Some("value"),
            _ => return known_text(text),
        };
        let classes = found[1].split(',').map(|class| class_word(records, class.trim()));
        let one_of = Part::one_of(classes.collect::<Result<_, _>>()?);
        return Ok(match kind {
            Some(kind) => Part::inside(kind, one_of),
            None => one_of,
        });
    }
    known_text(text)
}

/// Splits `a & b` or `a | b` of the tables into parts.
fn words(text: &str) -> Part {
    if text.contains(" | ") {
        return Part::OneOf(text.split(" | ").map(Part::word).collect());
    }
    if text.contains(" & ") {
        return Part::All(text.split(" & ").map(Part::word).collect());
    }
    Part::word(text)
}

fn known_text(text: &str) -> Result<Part, String> {
    let normal = text.replace("$_self", "$").split_whitespace().collect::<Vec<_>>().join(" ");
    let digits = Regex::new(r"-?\b[0-9]+\b").map_err(|error| error.to_string())?;
    // The number is the last one: `getI1SameShape` has none.
    let number = digits.find_iter(&normal).last().map(|found| found.range());
    for (cpp, word) in TEXTS {
        let same = match &number {
            Some(range) if cpp.contains('N') => {
                let (before, after) = (&normal[..range.start], &normal[range.end..]);
                cpp == format!("{before}N{after}")
            }
            _ => cpp == normal,
        };
        if same {
            let number = number.map(|range| normal[range].to_owned()).unwrap_or_default();
            return Ok(words(&word.replace('N', &number)));
        }
    }
    Err(format!("the C++ text '{text}' isn't known"))
}

/// The words for a C++ class: a builtin one, or one that a dialect declares.
pub fn class_word(records: &Records, class: &str) -> Result<Part, String> {
    let short = class.trim().trim_start_matches("::").trim_start_matches("mlir::");
    if let Some((_, word)) = CLASSES.iter().find(|(known, _)| *known == short) {
        return Ok(words(word));
    }
    if short.ends_with("Interface") {
        let name = short.rsplit("::").next().unwrap_or(short);
        return Ok(Part::word(format!("interface({name})")));
    }
    let mut defs = records.of_class("TypeDef").chain(records.of_class("AttrDef"));
    let of_class = |def: &Record<'_>| {
        let own = def.text("cppType").unwrap_or_default();
        own.trim_start_matches("::").trim_start_matches("mlir::") == short
    };
    let found = defs.find(of_class);
    let name =
        found.and_then(|def| Some((def.def("dialect")?.text("name")?, def.text("mnemonic")?)));
    let (dialect, name) = name.ok_or_else(|| format!("the C++ class '{class}' isn't known"))?;
    Ok(Part::word(format!("is({dialect}.{name})")))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn writes_only_the_parentheses_that_are_needed() {
        let word = Part::word;
        let not = |part| Part::Not(Box::new(part));
        let int = Part::all(vec![word("signless"), word("any"), not(word("width(0)"))]);
        let either = Part::one_of(vec![int.clone(), word("index"), word("index")]);
        assert_eq!(either.to_string(), "signless & !width(0) | index");
        let both = Part::all(vec![either.clone(), word("ranked")]);
        assert_eq!(both.to_string(), "(signless & !width(0) | index) & ranked");
        assert_eq!(not(either).to_string(), "!(signless & !width(0) | index)");
        assert_eq!(Part::inside("element", int).to_string(), "element(signless & !width(0))");
    }

    #[test]
    fn knows_the_texts() {
        let records = Records::read("{}").expect("no records");
        let shown = |text| leaf(&records, text).map(|part| part.to_string());
        assert_eq!(shown("($_self.isSignlessInteger(32))"), Ok("signless(32)".to_owned()));
        assert_eq!(shown("(!$_self.isInteger(0))"), Ok("!width(0)".to_owned()));
        assert_eq!(
            shown("(::llvm::cast<::mlir::IntegerAttr>($_self).getInt() >= -3)"),
            Ok("min(-3)".to_owned())
        );
        assert_eq!(
            shown("(::llvm::isa<::mlir::VectorType, ::mlir::FloatType>($_self))"),
            Ok("vector | float".to_owned())
        );
        assert_eq!(
            shown(
                "(::llvm::isa<::mlir::FunctionType>(::llvm::cast<::mlir::TypeAttr>($_self).getValue()))"
            ),
            Ok("value(function)".to_owned())
        );
        assert_eq!(
            shown("($_self.isPretty())"),
            Err("the C++ text '$_self.isPretty()' isn't known".to_owned())
        );
    }
}
