//! Declarations of dialects, which are data: which operations there are, what each takes and gives,
//! what always holds for it, and how it is written.
//!
//! They come from a TOML file for each dialect. For MLIR's own dialects `forklift-declare` writes
//! the file from what `llvm-tblgen` says about MLIR's `.td` files.

pub(crate) mod check;
pub mod condition;
pub mod format;
mod load;
mod missing;
pub(crate) mod params;
pub mod property;
mod shape;
mod tokens;

use std::sync::Arc;

pub use check::shape_fits;
pub use condition::{Condition, Subject};
pub use load::load;
pub use property::Property;

use crate::dialect::Trait;

/// A named condition, with the words that an error uses for it.
#[derive(Clone, PartialEq, Debug)]
pub struct Constraint {
    /// Its name in the declarations.
    pub name: String,
    /// What it asks for, such as `signless integer`.
    pub summary: String,
    /// The condition.
    pub condition: Condition,
    /// The part of it that is tested while a text is read. The rest is left to the checks that come
    /// after reading.
    pub class: Option<Condition>,
    /// The one type that a value or attribute of this kind has. The text can leave it out.
    pub only_type: Option<String>,
    /// How it is kept and written, if it is a property and not an attribute.
    pub property: Option<Property>,
}

/// How many values a name stands for.
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum Count {
    /// One.
    One,
    /// One or none.
    Optional,
    /// Any number.
    Many,
    /// Any number of groups, with their sizes in the attribute of this name.
    Groups(String),
}

/// Operands or results with a name.
#[derive(Clone, PartialEq, Debug)]
pub struct Slot {
    /// The name.
    pub name: String,
    /// What the type of each has to be.
    pub constraint: Arc<Constraint>,
    /// How many there are.
    pub count: Count,
}

/// An attribute with a name that the operation knows.
#[derive(Clone, PartialEq, Debug)]
pub struct AttrSlot {
    /// The name.
    pub name: String,
    /// What it has to be.
    pub constraint: Arc<Constraint>,
    /// Whether it can be missing.
    pub optional: bool,
    /// The text of the attribute that a missing one stands for.
    pub default: Option<String>,
}

impl AttrSlot {
    /// Whether an operation without it is wrong. A property always has a value.
    #[must_use]
    pub fn is_needed(&self) -> bool {
        !self.optional && self.default.is_none() && self.constraint.property.is_none()
    }
}

/// Regions with a name.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct RegionSlot {
    /// The name.
    pub name: String,
    /// The least and the largest number of blocks, if they matter.
    pub blocks: Option<(usize, Option<usize>)>,
    /// Whether it stands for any number of regions.
    pub many: bool,
}

/// Where a block to jump to has to be.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum BlockPlace {
    /// Anywhere.
    Any,
    /// Right after the operation's block.
    Next,
    /// Somewhere after the operation's block.
    Later,
}

/// Blocks to jump to, with a name.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct SuccessorSlot {
    /// The name.
    pub name: String,
    /// Where they have to be.
    pub place: BlockPlace,
    /// Whether it stands for any number of blocks.
    pub many: bool,
}

/// How a type follows from another.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Derived {
    /// The element type of a shaped type.
    Element,
    /// The same shape with `i1` elements.
    BoolLike,
    /// The inputs of a function type.
    Inputs,
    /// The results of a function type.
    Results,
    /// The type itself.
    Same,
}

/// Something that holds for every operation of a kind, and is checked.
#[derive(Clone, PartialEq, Debug)]
pub enum Rule {
    /// A trait without parameters.
    Trait(Trait),
    /// The named values have one type.
    SameTypes(Vec<String>),
    /// The type of one follows from that of another. The text says what is wrong otherwise.
    TypesFollow {
        /// The value or attribute that is known.
        from: String,
        /// The value whose type follows.
        to: String,
        /// How.
        by: Derived,
        /// What holds, in words.
        summary: String,
    },
    /// It is directly inside one of these.
    Parent(Vec<String>),
    /// It is somewhere inside one of these.
    Ancestor(Vec<String>),
    /// Each region is one block that ends with this operation, which the text leaves out.
    ImplicitEnd(String),
}

/// What a declaration says about an operation's parts.
#[derive(Clone, PartialEq, Debug, Default)]
pub struct Shape {
    /// One line about it.
    pub summary: String,
    /// The name of its type in Rust. For MLIR's operations it is that of the C++ class.
    pub class: String,
    /// The operands.
    pub operands: Vec<Slot>,
    /// The results.
    pub results: Vec<Slot>,
    /// The properties, and then the attributes.
    pub attrs: Vec<AttrSlot>,
    /// The regions.
    pub regions: Vec<RegionSlot>,
    /// The blocks that it can jump to.
    pub successors: Vec<SuccessorSlot>,
    /// What else holds.
    pub rules: Vec<Rule>,
    /// Its syntax.
    pub format: Option<String>,
    /// The interfaces that it answers, by their names in MLIR.
    pub interfaces: Vec<String>,
    /// What it does to memory: `read`, `write`, `allocate` or `free`, and then the operand or
    /// result that this is about, if it is about one.
    pub effects: Vec<(Effect, Option<String>)>,
    /// What a function has to add, because a declaration can't hold it.
    pub by_hand: Vec<ByHand>,
}

/// Something that an operation does to memory.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Effect {
    /// It looks at memory.
    Read,
    /// It changes memory.
    Write,
    /// It makes new memory.
    Allocate,
    /// It gives memory back.
    Free,
}

/// A part of an operation that is a function.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum ByHand {
    /// A check of the operation.
    Verify,
    /// A check that comes after those of the operations inside.
    VerifyRegions,
    /// A syntax that is no format.
    Syntax,
    /// Computing it while compiling.
    Fold,
    /// Patterns that bring it into its usual form.
    Canonicalize,
}

/// A set of named numbers.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Cases {
    /// The name.
    pub name: String,
    /// What C++ calls it, for error messages.
    pub cpp: String,
    /// What it is, for error messages.
    pub summary: String,
    /// The width of the integer type that holds one.
    pub width: u32,
    /// The cases in order.
    pub cases: Vec<(String, i64)>,
    /// What stands between cases that are given together, if they can be.
    pub separator: Option<String>,
    /// Whether a case of several bits is written instead of these bits.
    pub groups_first: bool,
    /// Whether MLIR also declares it as a kind of attribute. As a parameter it is read with other
    /// messages then, and written without quotes.
    pub is_attribute: bool,
}

/// What a parameter of a type or an attribute can be. Each is kept as an attribute.
#[derive(Clone, PartialEq, Debug)]
pub enum ParamKind {
    /// A number of up to 64 bits, as an `i64`.
    Int {
        /// How many bits it has.
        width: u32,
        /// Whether it can be below 0.
        signed: bool,
    },
    /// `true` or `false`.
    Bool,
    /// A text.
    String,
    /// A float, with its type.
    Float,
    /// A type for which the condition holds.
    Type(Condition),
    /// An attribute for which the condition holds.
    Attr(Condition),
    /// A type of this dialect with this name.
    DeclaredType(String, String),
    /// An attribute of this dialect with this name.
    DeclaredAttr(String, String),
    /// One of the numbers of an enum, as an `i64`.
    Case(String),
    /// Several.
    List(Box<ParamKind>),
}

/// A parameter of a type or an attribute.
#[derive(Clone, PartialEq, Debug)]
pub struct ParamSlot {
    /// The name.
    pub name: String,
    /// What it is.
    pub kind: ParamKind,
    /// Whether it can be missing.
    pub optional: bool,
    /// The text of what a missing one stands for.
    pub default: Option<String>,
    /// Its type in the C++ of MLIR, for errors.
    pub cpp: Option<String>,
}
