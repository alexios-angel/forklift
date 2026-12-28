//! What a type and an attribute can be.

use std::sync::OnceLock;
use std::sync::atomic::AtomicU64;

use crate::affine::{AffineMap, IntegerSet};
use crate::dialect::Dialect;
use crate::float::FloatKind;
use crate::int::Int;
use crate::store::Store;

/// Declares the numbers that name things in a [`crate::Context`].
macro_rules! handles {
    ($($(#[$doc:meta])* $name:ident),* $(,)?) => {$(
        $(#[$doc])*
        #[derive(Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Debug)]
        pub struct $name(pub(crate) std::num::NonZeroU32);
        impl $name {
            pub(crate) const fn of(row: u32) -> Self {
                match std::num::NonZeroU32::new(row + 1) {
                    Some(number) => Self(number),
                    None => panic!("too many rows"),
                }
            }
            pub(crate) fn row(self) -> u32 {
                self.0.get() - 1
            }
            /// The number itself. It tells nothing but which ones are equal.
            #[must_use]
            pub fn number(self) -> u32 {
                self.row()
            }
        }
    )*};
}

handles! {
    /// A text that the context keeps once. Equal texts have equal numbers.
    Str,
    /// A type. Equal types have equal numbers.
    Type,
    /// An attribute. Equal attributes have equal numbers.
    Attr,
    /// The name of a kind of operation, such as `arith.addi`.
    OpName,
}

impl Type {
    /// `index`, the type of sizes.
    pub const INDEX: Self = Self::of(0);
    /// `none`.
    pub const NONE: Self = Self::of(1);
    /// `token`.
    pub const TOKEN: Self = Self::of(2);
    /// `i1`, the type of truth values.
    pub const I1: Self = Self::of(3);
    /// `i32`.
    pub const I32: Self = Self::of(4);
    /// `i64`.
    pub const I64: Self = Self::of(5);
    /// `f64`.
    pub const F64: Self = Self::of(6);

    /// The types above, in the order of their numbers.
    pub(crate) fn fixed() -> [TypeData; 7] {
        let int = |width| TypeData::Integer { width, sign: Sign::None };
        [
            TypeData::Index,
            TypeData::None,
            TypeData::Token,
            int(1),
            int(32),
            int(64),
            TypeData::Float(FloatKind::F64),
        ]
    }
}

impl Attr {
    /// `unit`, whose being there is all it says.
    pub const UNIT: Self = Self::of(0);
    /// `false`.
    pub const FALSE: Self = Self::of(1);
    /// `true`.
    pub const TRUE: Self = Self::of(2);
    /// `{}`.
    pub const EMPTY: Self = Self::of(3);
    /// `loc(unknown)`.
    pub const UNKNOWN: Self = Self::of(4);
    /// `[]`.
    pub const NO_ITEMS: Self = Self::of(5);

    pub(crate) fn fixed() -> [AttrData; 6] {
        let bit = |bit| AttrData::Integer { ty: Type::I1, value: Int::from_u64(1, bit) };
        [
            AttrData::Unit,
            bit(0),
            bit(1),
            AttrData::Dict([].into()),
            AttrData::Location(Location::Unknown),
            AttrData::Array([].into()),
        ]
    }
}

/// The size of a dimension that is only known when the program runs.
pub const DYNAMIC: i64 = i64::MIN;

/// Whether an integer type says how to read its top bit.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Sign {
    /// `i8`: each operation says it.
    None,
    /// `si8`
    Signed,
    /// `ui8`
    Unsigned,
}

/// What a type is.
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
#[allow(missing_docs)] // The fields are what MLIR's language reference calls them.
pub enum TypeData {
    Index,
    None,
    Token,
    Integer {
        width: u32,
        sign: Sign,
    },
    Float(FloatKind),
    Complex(Type),
    Function {
        inputs: Box<[Type]>,
        results: Box<[Type]>,
    },
    Tuple(Box<[Type]>),
    Vector {
        shape: Box<[i64]>,
        scalable: Box<[bool]>,
        element: Type,
    },
    Tensor {
        shape: Box<[i64]>,
        element: Type,
        encoding: Option<Attr>,
    },
    UnrankedTensor {
        element: Type,
    },
    MemRef {
        shape: Box<[i64]>,
        element: Type,
        layout: Attr,
        space: Option<Attr>,
    },
    UnrankedMemRef {
        element: Type,
        space: Option<Attr>,
    },
    /// A type of a dialect that isn't known, kept as its text.
    Opaque {
        dialect: Str,
        text: Str,
    },
    /// A type that a dialect declares. The number is its place among all declared types.
    Dialect {
        definition: u32,
        params: Params,
    },
}

/// The types that a function takes and gives.
pub type Signature = (Vec<Type>, Vec<Type>);

/// The parameters of a declared type or attribute; an optional one can be missing.
pub type Params = Box<[Option<Attr>]>;

/// What an attribute is.
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
#[allow(missing_docs)]
pub enum AttrData {
    Unit,
    Integer {
        ty: Type,
        value: Int,
    },
    Float {
        ty: Type,
        bits: u128,
    },
    String {
        text: Str,
        ty: Option<Type>,
    },
    Array(Box<[Attr]>),
    /// Sorted by name, and each name once. [`crate::Context::dict`] makes one from any order.
    Dict(Box<[(Str, Attr)]>),
    Type(Type),
    Symbol {
        root: Str,
        nested: Box<[Str]>,
    },
    Map(AffineMap),
    Set(IntegerSet),
    /// `array<i32: 1, 2>`. Each element takes whole bytes, lowest first.
    DenseArray {
        element: Type,
        count: usize,
        bytes: Box<[u8]>,
    },
    /// `dense<...>`. One element stands for all when they are equal.
    Dense {
        ty: Type,
        bytes: Box<[u8]>,
    },
    /// `dense<["a", "b"]>`
    DenseStrings {
        ty: Type,
        texts: Box<[Str]>,
    },
    Sparse {
        ty: Type,
        indices: Attr,
        values: Attr,
    },
    Strided {
        offset: i64,
        strides: Box<[i64]>,
    },
    /// Data that the file keeps at its end under a key.
    Resource {
        ty: Type,
        key: Str,
    },
    /// Equal to nothing but itself.
    Distinct {
        id: u64,
        value: Attr,
    },
    Location(Location),
    /// An attribute of a dialect that isn't known, kept as its text.
    Opaque {
        dialect: Str,
        text: Str,
        ty: Type,
    },
    /// An attribute that a dialect declares. The number is its place among all declared ones.
    Dialect {
        definition: u32,
        params: Params,
    },
}

/// Where in a source something came from. The attributes in it are locations too.
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
#[allow(missing_docs)]
pub enum Location {
    Unknown,
    /// A range in a file; lines and columns count from 1.
    File {
        name: Str,
        start: (u32, u32),
        end: (u32, u32),
    },
    Name {
        name: Str,
        child: Attr,
    },
    CallSite {
        callee: Attr,
        caller: Attr,
    },
    Fused {
        parts: Box<[Attr]>,
        metadata: Option<Attr>,
    },
}

/// A kind of operation. Two dialects can declare the same name; their operations are of two kinds.
#[derive(Debug)]
pub(crate) struct Kind {
    pub(crate) text: Str,
    /// Where its declaration is, if it has one.
    pub(crate) declared: Option<Declared>,
    /// What missing attributes stand for.
    pub(crate) defaults: OnceLock<Box<[(Str, Attr, Fill)]>>,
}

/// What is done about a missing attribute that stands for another.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Fill {
    /// The other is put there. A format leaves it out.
    Default,
    /// It stays missing. A format leaves the other out.
    Optional,
    /// The other is put there, and is written like any other value.
    Zero,
}

/// A place in a dialect: the dialect's number and the place among its operations, types or
/// attributes.
pub(crate) type Declared = (u32, u32);

impl PartialEq for Kind {
    fn eq(&self, other: &Self) -> bool {
        (self.text, self.declared) == (other.text, other.declared)
    }
}
impl Eq for Kind {}
impl std::hash::Hash for Kind {
    fn hash<H: std::hash::Hasher>(&self, state: &mut H) {
        (self.text, self.declared).hash(state);
    }
}

/// Everything that is kept once. Contexts can share it.
#[derive(Default)]
pub(crate) struct Stores {
    pub(crate) texts: Store<Box<str>>,
    pub(crate) types: Store<TypeData>,
    pub(crate) attrs: Store<AttrData>,
    pub(crate) names: Store<Kind>,
    pub(crate) sources: Store<crate::location::Source>,
    pub(crate) dialects: Store<Dialect>,
    pub(crate) type_defs: Store<Declared>,
    pub(crate) attr_defs: Store<Declared>,
    /// How many `distinct` attributes there are.
    pub(crate) distinct: AtomicU64,
}
