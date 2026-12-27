//! What a dialect declares: its operations, types and attributes, and what is known about them.

use std::sync::Arc;

use crate::body::OpRef;
use crate::context::Context;
use crate::location::Checked;
use crate::text::{OpReader, ParsedOp, Printer};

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
}

/// Something that holds for every operation of a kind.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Trait {
    /// Nothing inside uses a value from around it.
    IsolatedFromAbove,
    /// It takes no operands.
    ZeroOperands,
    /// It gives no results.
    ZeroResults,
    /// It ends its block.
    Terminator,
    /// Each region has at most one block.
    SingleBlock,
    /// Its blocks need no terminator.
    NoTerminator,
    /// Names inside it are looked up in it.
    SymbolTable,
    /// Its regions are graphs: a value may be used before it is made.
    GraphRegion,
    /// Operations of its own dialect directly inside are written without the dialect's name.
    DefaultDialect,
    /// It may make values of the `token` type.
    TokenProducer,
    /// It may use values of the `token` type.
    TokenConsumer,
}

/// A check of one operation, beyond what its declaration says.
pub type Verify = Arc<dyn Fn(&Context, OpRef<'_>) -> Checked + Send + Sync>;

/// Writes what comes after the name in an operation's own syntax.
pub type Print = Arc<dyn for<'a> Fn(&mut Printer<'a>, OpRef<'a>) + Send + Sync>;

/// Reads what [`Print`] writes.
pub type Parse = Arc<dyn for<'a> Fn(&mut OpReader<'a>, &mut ParsedOp) -> Checked + Send + Sync>;

/// What is known about a kind of operation.
#[derive(Clone, Default)]
pub struct OpDef {
    /// The full name, such as `arith.addi`.
    pub name: String,
    /// The attributes that are kept as properties.
    pub properties: Vec<String>,
    /// What holds for every one.
    pub traits: Vec<Trait>,
    /// A check written by hand.
    pub verify: Option<Verify>,
    /// The operation's own syntax. Without one, the generic form is used.
    pub print: Option<Print>,
    /// Reads the operation's own syntax.
    pub parse: Option<Parse>,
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

/// What is known about a type or an attribute that takes parameters.
#[derive(Clone, Default)]
pub struct ParamDef {
    /// The name after the dialect's.
    pub name: String,
    /// Which parameter is the type of an attribute's value, if one is.
    pub typed_by: Option<usize>,
}
