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
    /// `element(...)`, `each(...)`, `value(...)` or `of_type(...)`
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
    fn not(inner: Self) -> Self {
        match inner {
            Self::Not(inner) => *inner,
            inner => Self::Not(Box::new(inner)),
        }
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
const CLASSES: [(&str, &str); 43] = [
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
    ("DenseStringElementsAttr", "string_elements"),
    ("SymbolRefAttr", "symbol"),
    ("FlatSymbolRefAttr", "flat_symbol"),
    ("TypeAttr", "type_attr"),
    ("AffineMapAttr", "map"),
    ("TypedAttr", "typed"),
    ("LocationAttr", "location"),
];

/// C++ texts with a number or without, and the words for them. `$` stands for the subject.
const TEXTS: [(&str, &str); 40] = [
    ("true", "any"),
    ("$.isIndex()", "index"),
    ("$.isF32()", "f32"),
    ("$.isF64()", "f64"),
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
    ("$.hasRank()", "ranked"),
    ("::llvm::cast<::mlir::ShapedType>($).hasRank()", "ranked"),
    ("::llvm::cast<::mlir::ShapedType>($).hasStaticShape()", "static_shape"),
    ("::llvm::cast<::mlir::ShapedType>($).getRank() == N", "rank(N)"),
    ("::llvm::cast<::mlir::ShapedType>($).getRank() >= N", "least_rank(N)"),
    ("::llvm::cast<::mlir::VectorType>($).getRank() > 0", "least_rank(1)"),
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
    // These are about properties, and an optional one is kept as an array.
    ("$ >= N", "min(N)"),
    ("$ <= N", "max(N)"),
    ("$.empty()", "count(0)"),
    ("!$.has_value()", "count(0)"),
    ("::llvm::all_of(numbers, [&](auto v) { return v > 0; })", "all_positive"),
    ("::llvm::all_of(numbers, [&](auto v) { return v >= 0; })", "none_negative"),
    ("llvm::is_sorted(numbers)", "sorted"),
    (
        "[](numbers a) { return std::adjacent_find(std::begin(a), std::end(a)) == std::end(a); }(numbers)",
        "no_repeats",
    ),
    ("::mlir::LLVM::isCompatibleOuterType($)", "compatible"),
];

/// C++ texts for a part of the subject, and the word for a condition on that part.
const PARTS: [(&str, &str); 6] = [
    ("::llvm::cast<::mlir::TypeAttr>($).getValue()", "value"),
    ("::llvm::cast<::mlir::IntegerAttr>($).getType()", "of_type"),
    ("::llvm::cast<::mlir::DenseIntElementsAttr>($).getType()", "of_type"),
    ("::llvm::cast<::mlir::DenseFPElementsAttr>($).getType()", "of_type"),
    ("::mlir::cast<StringAttr>($).getType()", "of_type"),
    ("$.getElementType()", "element"),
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
        "PredCombinerNot" => only().map(Part::not),
        "PredCombinerSubstLeaves" => {
            let to = predicate.text("replacement").unwrap_or_default();
            // What wraps the subject. The predicate around it names the first ones.
            let kind = match to {
                "elementType" | "attr" | "t" | "baseIface" => return only(),
                "(*($_self))" => "each",
                _ if to.ends_with("::mlir::TypeAttr>($_self).getValue()") => "value",
                _ if to.ends_with("<StringAttr>($_self).getType()") => "of_type",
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
            } else if EACH.iter().any(|start| prefix.starts_with(start)) {
                "each"
            } else if prefix.starts_with("[](const ") {
                return only();
            } else {
                return Err(format!("the predicate is put in '{prefix}...{suffix}'"));
            };
            only().map(|inner| Part::inside(kind, inner))
        }
        other => Err(format!("a predicate of kind {other}")),
    }
}

/// How a predicate begins that is about each item of an array, a tuple or a property.
const EACH: [&str; 3] = [
    "::llvm::all_of(::llvm::cast<::mlir::ArrayAttr>($_self)",
    "::llvm::all_of(::llvm::cast<::mlir::TupleType>($_self).getTypes()",
    "::llvm::all_of($_self, ",
];

fn regex(text: &str) -> Result<Regex, String> {
    Regex::new(text).map_err(|error| error.to_string())
}

/// The condition for a C++ expression.
fn leaf(records: &Records, text: &str) -> Result<Part, String> {
    let text = text.replace("$_self", "$").split_whitespace().collect::<Vec<_>>().join(" ");
    let numbers =
        regex(r"::llvm::cast<Dense\w+ArrayAttr>\(\$\)\.asArrayRef\(\)|::llvm::ArrayRef<int\d+_t>")?;
    let text = numbers.replace_all(&text.replace(") .", ")."), "numbers").into_owned();
    expression(records, &text)
}

fn expression(records: &Records, text: &str) -> Result<Part, String> {
    let text = without_parentheses(text);
    if let Some(words) = known_text(text)? {
        return Ok(words);
    }
    if let Some(inner) = text.strip_prefix('!') {
        return expression(records, inner).map(Part::not);
    }
    let sides = sides_of_and(text);
    if sides.len() > 1 {
        let sides = sides.into_iter().map(|side| expression(records, side));
        return Ok(Part::all(sides.collect::<Result<_, _>>()?));
    }
    if let Some(found) = regex(r"^::llvm::isa<(.+?)>\(\$\)$")?.captures(text) {
        let classes = found[1].split(',').map(|class| class_word(records, class.trim()));
        return Ok(Part::one_of(classes.collect::<Result<_, _>>()?));
    }
    if let Some((cpp, kind)) = PARTS.iter().find(|(cpp, _)| text.contains(cpp)) {
        let inner = expression(records, &text.replace(cpp, "$"))?;
        return Ok(Part::inside(kind, inner));
    }
    let shape = regex(r"^\$\.getShape\(\) == ::mlir::ArrayRef<int64_t>\(\{([0-9, ]+)\}\)$")?;
    match shape.captures(text) {
        Some(found) => Ok(Part::word(format!("shape({})", found[1].replace(", ", "x")))),
        None => Err(format!("the C++ text '{}' isn't known", text.replace('$', "$_self"))),
    }
}

/// Goes past parentheses around the whole text.
fn without_parentheses(text: &str) -> &str {
    let text = text.trim();
    let Some(inner) = text.strip_prefix('(').and_then(|rest| rest.strip_suffix(')')) else {
        return text;
    };
    // `(a) && (b)` begins and ends with one too, but they don't belong together.
    let mut depth = 0_i32;
    let is_one = inner.chars().all(|c| {
        depth += i32::from(c == '(') - i32::from(c == ')');
        depth >= 0
    });
    if is_one { without_parentheses(inner) } else { text }
}

/// The sides of the `&&` that are in no parentheses.
fn sides_of_and(text: &str) -> Vec<&str> {
    let (mut sides, mut start, mut depth) = (Vec::new(), 0, 0_i32);
    for (at, c) in text.char_indices() {
        depth += i32::from("({".contains(c)) - i32::from(")}".contains(c));
        if depth == 0 && at >= start && text[at..].starts_with("&&") {
            sides.push(&text[start..at]);
            start = at + 2;
        }
    }
    sides.push(&text[start..]);
    sides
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

fn known_text(text: &str) -> Result<Option<Part>, String> {
    // The number is the last one: `getI1SameShape` has none.
    let number = regex(r"-?\b[0-9]+\b")?.find_iter(text).last().map(|found| found.range());
    let found = TEXTS.iter().find(|(cpp, _)| match &number {
        Some(range) if cpp.contains('N') => {
            *cpp == format!("{}N{}", &text[..range.start], &text[range.end..])
        }
        _ => *cpp == text,
    });
    let number = number.map(|range| &text[range]).unwrap_or_default();
    Ok(found.map(|(_, word)| words(&word.replace('N', number))))
}

/// Whether a record is for a C++ class, which can be named without its namespace.
pub fn is_class(record: Record<'_>, class: &str) -> bool {
    let own = record.text("cppType").unwrap_or_default();
    own.strip_suffix(class).is_some_and(|before| before.is_empty() || before.ends_with("::"))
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
    let found = defs.find(|def| is_class(*def, short));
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
        let floats = "::llvm::cast<::mlir::DenseFPElementsAttr>($_self).getType()";
        let both = format!(
            "({floats}.getElementType().isF32() && {floats}.getShape() == ::mlir::ArrayRef<int64_t>({{4, 8}}))"
        );
        assert_eq!(shown(&both), Ok("of_type(element(f32)) & of_type(shape(4x8))".to_owned()));
        assert_eq!(
            shown("($_self >= 0) && (!$_self.empty())"),
            Ok("min(0) & !count(0)".to_owned())
        );
        assert_eq!(
            shown(
                "(::llvm::all_of(::llvm::cast<DenseI8ArrayAttr>($_self).asArrayRef(), [&](auto v) { return v > 0; }))"
            ),
            Ok("all_positive".to_owned())
        );
        assert_eq!(
            shown("($_self.isPretty())"),
            Err("the C++ text '$_self.isPretty()' isn't known".to_owned())
        );
    }
}
