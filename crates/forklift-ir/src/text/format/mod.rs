//! Reads and prints operations by the format in their declaration.
//!
//! What is read, in which order, and the messages follow the code that
//! `mlir/tools/mlir-tblgen/OpFormatGen.cpp` of LLVM 23.1.4 generates.

mod print;
mod property;
mod read;

use super::Operand;
use crate::body::{BlockId, RegionId};
use crate::context::Context;
use crate::data::{OpName, Type};
use crate::declare::format::{Element, Format, Group};
use crate::declare::{AttrSlot, Condition, Constraint, Property, Rule, Shape, Subject};
use crate::dialect::{Dialect, OpDef};

/// What a format has read so far. Each list has an entry for each slot of the declaration.
#[derive(Default)]
pub struct FormatState<'a> {
    /// The names of the operands.
    pub operands: Vec<Vec<Operand<'a>>>,
    /// The sizes of the groups, where operands come in groups.
    pub group_sizes: Vec<Vec<i32>>,
    /// The types of the operands.
    pub operand_types: Vec<Vec<Type>>,
    /// The types of the results.
    pub result_types: Vec<Vec<Type>>,
    /// The regions.
    pub regions: Vec<Vec<RegionId>>,
    /// The blocks to jump to.
    pub successors: Vec<Vec<BlockId>>,
    /// All operands, where the format has them in one place.
    all_operands: Vec<Operand<'a>>,
    /// Where they begin. Without such a place, where the operation begins.
    all_operands_at: usize,
    all_operand_types: Vec<Type>,
    all_result_types: Vec<Type>,
    /// Where the operands begin.
    places: Vec<usize>,
}

impl FormatState<'_> {
    /// Notes where a part begins, if it is an operand.
    fn set_place(&mut self, part: &Element, place: usize) {
        if let Element::Operand(at) = part {
            self.places[*at] = place;
        }
    }
}

/// What stays the same while an operation is read or printed.
#[derive(Clone, Copy)]
struct Declared<'d> {
    def: &'d OpDef,
    shape: &'d Shape,
    format: &'d Format,
    dialect: &'d Dialect,
}

impl<'d> Declared<'d> {
    fn of(cx: &'d Context, name: OpName) -> Option<Self> {
        let (def, dialect) = (cx.op_def(name)?, cx.op_dialect(name)?);
        Some(Self { def, shape: def.shape.as_deref()?, format: def.format.as_deref()?, dialect })
    }
    /// The operation that ends each region and that the text leaves out.
    fn implicit_end(self) -> Option<&'d str> {
        self.shape.rules.iter().find_map(|rule| match rule {
            Rule::ImplicitEnd(end) => Some(end.as_str()),
            _ => None,
        })
    }
}

impl Constraint {
    pub(crate) fn is_of_kind(&self, cx: &Context, subject: Subject) -> bool {
        self.class.as_ref().is_none_or(|class| class.holds_in(cx, None, subject))
    }
    fn declared(&self) -> Option<(&str, &str)> {
        match &self.class {
            Some(Condition::Declared(dialect, name)) => Some((dialect, name)),
            _ => None,
        }
    }
    fn is_symbol_name(&self) -> bool {
        self.name == "SymbolNameAttr"
    }
    fn is_numbers(&self) -> bool {
        use crate::declare::condition::Kind as K;
        matches!(
            &self.class,
            Some(Condition::Plain(
                K::DenseI1
                    | K::DenseI8
                    | K::DenseI16
                    | K::DenseI32
                    | K::DenseI64
                    | K::DenseF32
                    | K::DenseF64
            ))
        )
    }
    /// The type that `[1, 2]` has as elements.
    fn number_type(&self, cx: &Context) -> Type {
        use crate::declare::condition::Kind as K;
        use crate::float::FloatKind;
        match &self.class {
            Some(Condition::Plain(K::DenseI1)) => Type::I1,
            Some(Condition::Plain(K::DenseI8)) => cx.int_type(8),
            Some(Condition::Plain(K::DenseI16)) => cx.int_type(16),
            Some(Condition::Plain(K::DenseI32)) => Type::I32,
            Some(Condition::Plain(K::DenseF32)) => cx.float_type(FloatKind::F32),
            Some(Condition::Plain(K::DenseF64)) => Type::F64,
            _ => Type::I64,
        }
    }
}

/// The attribute that a clause sets by being there.
fn unit_attr<'d>(parts: &[Element], shape: &'d Shape) -> Option<&'d AttrSlot> {
    let [Element::Attr(at)] = parts else { return None };
    Some(&shape.attrs[*at]).filter(|slot| slot.constraint.is_unit())
}

/// The anchor of a group if it is a unit attribute that the group doesn't begin with.
fn unit_anchor<'d, 'g>(group: &'g Group, shape: &'d Shape) -> Option<(&'d AttrSlot, &'g Element)> {
    let Element::Attr(at) = &*group.anchor else { return None };
    let slot = &shape.attrs[*at];
    let begins = Group::to_read(&group.then).first() == Some(&group.anchor);
    (slot.constraint.is_unit() && !begins).then_some((slot, &*group.anchor))
}

impl Constraint {
    fn is_unit(&self) -> bool {
        self.condition == Condition::Plain(crate::declare::condition::Kind::Unit)
            || self.property == Some(Property::Unit)
    }
}
