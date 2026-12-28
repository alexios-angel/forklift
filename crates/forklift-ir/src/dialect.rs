//! What a dialect declares: its operations, types and attributes, and what is known about them.

use std::any::TypeId;
use std::sync::Arc;

use crate::body::{OpId, OpRef};
use crate::context::Context;
use crate::data::{Attr, Params, Str, Type};
use crate::declare::format::{Element, Format};
use crate::declare::property::Convert;
use crate::declare::{ByHand, Cases, ParamSlot, Shape, Subject};
use crate::interfaces::Interfaces;
use crate::location::Checked;
use crate::rewrite::{Fold, Materialize, Pattern};
use crate::symbol::SymbolTable;
use crate::text::{FormatState, OpReader, ParsedOp, Printer, Reader};

/// A set of operations, types and attributes with a common first name.
#[derive(Clone, Default)]
pub struct Dialect {
    /// The first name, without the dot.
    pub name: String,
    /// Whether it may have operations that it doesn't declare.
    pub allows_unknown: bool,
    /// The operations.
    pub ops: Vec<OpDef>,
    /// The types.
    pub types: Vec<ParamDef>,
    /// The attributes.
    pub attrs: Vec<ParamDef>,
    /// Sets of named numbers.
    pub enums: Vec<Cases>,
    /// The parts of formats that are written by hand.
    pub directives: Vec<Directive>,
    /// What makes the values of properties that are kept in a way of their own, by name.
    pub conversions: Vec<(&'static str, Convert)>,
    /// The short name that the dialect gives a type or an attribute, which can be a builtin one.
    pub short_name: Option<fn(&Context, Subject) -> Option<String>>,
    /// Checks the attributes that have the dialect's name in theirs, on operations of any dialect.
    pub check_attr: Option<CheckAttr>,
    /// Makes constants, for what folding its operations gives.
    pub materialize: Option<Materialize>,
    /// Folds those of its operations that don't fold themselves.
    pub fold: Option<Fold>,
    /// Whether constants inside a region of an operation should stay there. They always do where
    /// nothing from around can be used.
    pub keeps_constants: Option<fn(&Context, OpRef<'_>) -> bool>,
    /// Patterns that bring operations of several kinds into their usual form.
    pub canonicalize: Vec<Pattern>,
    /// The Rust enum of its operations, if it has one.
    pub view: Option<TypeId>,
}

/// What an attribute stands on.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum AttrPlace {
    /// The operation.
    Operation,
    /// The argument with this number, of a function.
    Argument(usize),
    /// The result with this number, of a function.
    Result(usize),
}

/// The name of an operation without its dialect, a function that reads the operation's own syntax,
/// and one that writes it.
pub type OwnSyntax = (
    &'static str,
    for<'a> fn(&mut OpReader<'a>, &mut ParsedOp) -> Checked,
    for<'a> fn(&mut Printer<'a>, OpRef<'a>),
);

/// The name of an operation without its dialect, and a function that checks the operation.
pub type OwnCheck = (&'static str, fn(&Context, OpRef<'_>) -> Checked);

/// Checks an attribute by its name and value.
pub type CheckAttr = fn(&Context, OpRef<'_>, AttrPlace, (Str, Attr)) -> Checked;

impl Dialect {
    /// The declaration of an operation, to add what is written by hand.
    ///
    /// # Panics
    /// If the dialect has no such operation.
    pub fn op_mut(&mut self, name: &str) -> &mut OpDef {
        let is_named = |op: &&mut OpDef| op.name.split_once('.').is_some_and(|op| op.1 == name);
        let found = self.ops.iter_mut().find(is_named);
        found.unwrap_or_else(|| panic!("the dialect has no operation '{name}'"))
    }
    /// The declaration of a type, to add what is written by hand.
    ///
    /// # Panics
    /// If the dialect has no such type.
    pub fn type_mut(&mut self, name: &str) -> &mut ParamDef {
        let found = self.types.iter_mut().find(|ty| ty.name == name);
        found.unwrap_or_else(|| panic!("the dialect has no type '{name}'"))
    }
    /// The declaration of an attribute, to add what is written by hand.
    ///
    /// # Panics
    /// If the dialect has no such attribute.
    pub fn attr_mut(&mut self, name: &str) -> &mut ParamDef {
        let found = self.attrs.iter_mut().find(|attr| attr.name == name);
        found.unwrap_or_else(|| panic!("the dialect has no attribute '{name}'"))
    }
    /// Gives operations a syntax of their own.
    ///
    /// # Panics
    /// If the dialect has no operation with one of the names.
    pub fn add_syntax(&mut self, table: &[OwnSyntax]) {
        for &(name, parse, print) in table {
            let op = self.op_mut(name);
            op.parse = Some(Arc::new(parse));
            op.print = Some(Arc::new(print));
        }
    }
    /// Gives operations checks: those in the first table come before the checks of the operations
    /// inside, and those in the second after them.
    ///
    /// # Panics
    /// If the dialect has no operation with one of the names.
    pub fn add_checks(&mut self, before: &[OwnCheck], after: &[OwnCheck]) {
        for &(name, check) in before {
            self.op_mut(name).verify = Some(Arc::new(check));
        }
        for &(name, check) in after {
            self.op_mut(name).verify_regions = Some(Arc::new(check));
        }
    }
    /// The part of a format with this name.
    #[must_use]
    pub fn directive(&self, name: &str) -> Option<&Directive> {
        self.directives.iter().find(|directive| directive.name == name)
    }
}

/// Reads a part of an operation. The elements are the arguments of `custom<...>(...)`.
pub type ReadPart =
    for<'a> fn(&mut OpReader<'a>, &[Element], &mut FormatState<'a>, &mut ParsedOp) -> Checked;

/// `custom<Name>(...)` in a format.
#[derive(Clone, Default)]
pub struct Directive {
    /// The name.
    pub name: &'static str,
    /// Tells whether the part is there, where it can be left out.
    pub is_next: Option<fn(&OpReader<'_>) -> bool>,
    /// Reads it in an operation.
    pub read: Option<ReadPart>,
    /// Prints it in an operation.
    pub print: Option<for<'a> fn(&mut Printer<'a>, &[Element], OpRef<'a>)>,
    /// Reads it in a type or an attribute.
    pub read_params: Option<ReadParams>,
    /// Prints it in a type or an attribute.
    pub print_params: Option<fn(&mut Printer<'_>, &[Element], &Params)>,
}

/// Reads a part of a type's or an attribute's syntax into its parameters.
pub type ReadParams = fn(&mut Reader<'_>, &[Element], &mut [Option<Attr>]) -> Checked;

/// Declares [`Trait`] with the names that declarations use, which are MLIR's.
macro_rules! traits {
    ($($(#[$doc:meta])* $name:ident = $text:literal,)*) => {
        /// Something that holds for every operation of a kind.
        #[derive(Clone, Copy, PartialEq, Eq, Debug)]
        pub enum Trait { $($(#[$doc])* $name,)* }
        impl Trait {
            /// Finds a trait by its name in a declaration.
            #[must_use]
            pub fn from_name(name: &str) -> Option<Self> {
                match name { $($text => Some(Self::$name),)* _ => None }
            }
        }
    };
}

traits! {
    /// Nothing inside uses a value from around it.
    IsolatedFromAbove = "IsolatedFromAbove",
    /// It takes no operands.
    ZeroOperands = "ZeroOperands",
    /// It gives no results.
    ZeroResults = "ZeroResults",
    /// It ends its block.
    Terminator = "Terminator",
    /// Each region has at most one block.
    SingleBlock = "SingleBlock",
    /// Its blocks need no terminator.
    NoTerminator = "NoTerminator",
    /// Its regions take no arguments.
    NoRegionArguments = "NoRegionArguments",
    /// Names inside it are looked up in it.
    SymbolTable = "SymbolTable",
    /// It has a name that others can use to refer to it.
    Symbol = "Symbol",
    /// Its regions are graphs: a value may be used before it is made.
    GraphRegion = "GraphRegion",
    /// Operations of its own dialect directly inside are written without the dialect's name.
    DefaultDialect = "DefaultDialect",
    /// It may make values of the `token` type.
    TokenProducer = "TokenProducer",
    /// It may use values of the `token` type.
    TokenConsumer = "TokenConsumer",
    /// An attribute says how many operands each name stands for.
    OperandSegments = "AttrSizedOperandSegments",
    /// An attribute says how many results each name stands for.
    ResultSegments = "AttrSizedResultSegments",
    /// The names that stand for many operands stand for the same number each.
    SameOperandCount = "SameVariadicOperandSize",
    /// The names that stand for many results stand for the same number each.
    SameResultCount = "SameVariadicResultSize",
    /// The operands can be swapped.
    Commutative = "Commutative",
    /// Doing it twice is the same as doing it once.
    Idempotent = "Idempotent",
    /// Doing it twice undoes it.
    Involution = "Involution",
    /// It makes a constant.
    ConstantLike = "ConstantLike",
    /// It gives its operands to the operation around it.
    ReturnLike = "ReturnLike",
    /// It does nothing but compute its results, and can always be done early.
    Pure = "Pure",
    /// It doesn't touch memory, but it may not be right to do it early.
    NoMemoryEffect = "NoMemoryEffect",
    /// It does to memory what the operations inside it do.
    RecursiveMemoryEffects = "RecursiveMemoryEffects",
    /// It can be done early if all inside it can.
    RecursivelySpeculatable = "RecursivelySpeculatable",
    /// What it allocates on the stack is freed when it ends.
    AllocationScope = "AutomaticAllocationScope",
    /// The start of its region is where affine symbols are defined.
    AffineScope = "AffineScope",
    /// What it does to a vector or tensor, it does to each element.
    Elementwise = "Elementwise",
    /// All operands have one type.
    SameTypeOperands = "SameTypeOperands",
    /// All operands and results have one type.
    SameOperandsAndResultType = "SameOperandsAndResultType",
    /// All operands have one shape.
    SameOperandsShape = "SameOperandsShape",
    /// All operands and results have one shape.
    SameOperandsAndResultShape = "SameOperandsAndResultShape",
    /// All operands have one element type.
    SameOperandsElementType = "SameOperandsElementType",
    /// All operands and results have one element type.
    SameOperandsAndResultElementType = "SameOperandsAndResultElementType",
    /// All operands and results have the same number of dimensions.
    SameOperandsAndResultRank = "SameOperandsAndResultRank",
    /// Tensors that go in and come out have the same sizes.
    SameInputOutputTensorDims = "SameInputOutputTensorDims",
    /// The condition is one `i1`, or has the shape of the result.
    ConditionFitsShape = "BooleanConditionOrMatchingShape",
}

/// A check of one operation, beyond what its declaration says.
pub type Verify = Arc<dyn Fn(&Context, OpRef<'_>) -> Checked + Send + Sync>;

/// Writes what comes after the name in an operation's own syntax.
pub type Print = Arc<dyn for<'a> Fn(&mut Printer<'a>, OpRef<'a>) + Send + Sync>;

/// Reads what [`Print`] writes.
pub type Parse = Arc<dyn for<'a> Fn(&mut OpReader<'a>, &mut ParsedOp) -> Checked + Send + Sync>;

/// Reads all that comes after the name, and makes the operation itself.
pub type Make = Arc<dyn for<'a> Fn(&mut OpReader<'a>) -> Checked<OpId> + Send + Sync>;

/// What is known about a kind of operation.
#[derive(Clone, Default)]
pub struct OpDef {
    /// The full name, such as `arith.addi`.
    pub name: String,
    /// The attributes that are kept as properties.
    pub properties: Vec<String>,
    /// What a missing property or attribute stands for, where no shape says so.
    pub defaults: Vec<(String, Attr)>,
    /// What holds for every one.
    pub traits: Vec<Trait>,
    /// Its parts, as its declaration names them.
    pub shape: Option<Arc<Shape>>,
    /// Its declared syntax, if it has one.
    pub format: Option<Arc<Format>>,
    /// A check written by hand.
    pub verify: Option<Verify>,
    /// A check written by hand that comes after those of the operations inside.
    pub verify_regions: Option<Verify>,
    /// The operation's own syntax. Without one, the generic form is used.
    pub print: Option<Print>,
    /// Whether `print` is code in another language. That is asked once for each operation, right or
    /// wrong. Rust's isn't asked about a wrong one, which is written in the generic form.
    pub print_is_foreign: bool,
    /// Reads the operation's own syntax.
    pub parse: Option<Parse>,
    /// Reads it too, where another language than Rust makes the operation.
    pub make: Option<Make>,
    /// What it answers to questions that can be asked about any operation.
    pub interfaces: Interfaces,
    /// Finds out what it gives while compiling.
    pub fold: Option<Fold>,
    /// Patterns that bring it into its usual form.
    pub canonicalize: Vec<Pattern>,
}

impl OpDef {
    /// Whether something holds for every operation of this kind.
    #[must_use]
    pub fn has(&self, what: Trait) -> bool {
        self.traits.contains(&what)
    }
    /// Whether each operation of this kind gets a [`crate::body::Body`] of its own.
    #[must_use]
    pub fn owns_body(&self) -> bool {
        let needed = [Trait::IsolatedFromAbove, Trait::ZeroOperands, Trait::ZeroResults];
        needed.into_iter().all(|what| self.has(what))
    }
}

/// Reads the parameters of a type or an attribute. The type is that of the attribute's value, if
/// something else gives it.
pub type ParseParams = Arc<dyn Fn(&mut Reader<'_>, Option<Type>) -> Checked<Params> + Send + Sync>;

/// Writes what [`ParseParams`] reads.
pub type PrintParams = Arc<dyn Fn(&mut Printer<'_>, &Params) + Send + Sync>;

/// Says what is wrong with the parameters of a type or an attribute.
pub type VerifyParams = Arc<dyn Fn(&Context, &Params) -> Result<(), String> + Send + Sync>;

/// Checks the symbols that the parameters of an attribute name.
pub type SymbolUses = fn(&Context, OpRef<'_>, &Params, &SymbolTable<'_>) -> Checked;

/// What is known about a type or an attribute that a dialect declares.
#[derive(Clone, Default)]
pub struct ParamDef {
    /// The name after the dialect's.
    pub name: String,
    /// The name of its record in the `.td` files of MLIR, for errors.
    pub record: Option<String>,
    /// The interfaces that it answers, by their names in MLIR.
    pub interfaces: Vec<String>,
    /// The parameters.
    pub params: Vec<ParamSlot>,
    /// Which parameter is the type of an attribute's value, if one is.
    pub typed_by: Option<usize>,
    /// Whether each gets its name as a short name: `#mode = #toy.mode<fast>`.
    pub alias: bool,
    /// The name of values of the type, if nothing else names them.
    pub value_name: Option<String>,
    /// The type of the numbers that stand for values of the type in a `dense` attribute, if it can
    /// have such elements.
    pub elements_as: Option<Type>,
    /// How the parameters are written.
    pub format: Option<Vec<Element>>,
    /// Reads them, if there is no format.
    pub parse: Option<ParseParams>,
    /// Writes them, if there is no format.
    pub print: Option<PrintParams>,
    /// A check written by hand.
    pub verify: Option<VerifyParams>,
    /// Checks the symbols that an attribute names, when an operation has it.
    pub symbol_uses: Option<SymbolUses>,
    /// What MLIR writes in C++ for it, and a dialect here by hand.
    pub by_hand: Vec<ByHand>,
}

impl ParamDef {
    /// Whether something is written after the name.
    #[must_use]
    pub fn has_syntax(&self) -> bool {
        self.format.is_some() || self.print.is_some()
    }
}
