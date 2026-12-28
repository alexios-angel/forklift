//! Lists that the syntaxes of several operations have in common: `(%a = %b)` and `(%i, 4)`.
//!
//! They follow `parseOptionalAssignmentList` in `mlir/lib/AsmParser/Parser.cpp` and
//! `parseDynamicIndexList` in `mlir/lib/Interfaces/ViewLikeInterface.cpp` of LLVM 23.1.4.

use super::ops::{Argument, OpReader, Operand, ParsedOp};
use super::print::Printer;
use super::read::Brackets;
use crate::body::ValueId;
use crate::data::{DYNAMIC, Type, TypeData};
use crate::location::{Checked, Diagnostic};

/// Numbers of which some are known, and the others are values.
#[derive(Default)]
pub struct IndexList<'a> {
    /// The numbers, with [`DYNAMIC`] in the place of each value.
    pub numbers: Vec<i64>,
    /// The values.
    pub values: Vec<Operand<'a>>,
}

/// Arguments of a region with what they are at first: `%arg = %value`.
#[derive(Default)]
pub struct Assignments<'a> {
    /// The arguments. Their types are still missing.
    pub args: Vec<Argument<'a>>,
    /// The values.
    pub values: Vec<Operand<'a>>,
}

impl<'a> OpReader<'a> {
    fn list(&mut self, mut each: impl FnMut(&mut Self) -> Checked) -> Checked {
        each(self)?;
        while self.text.accept(",") {
            each(self)?;
        }
        Ok(())
    }
    /// Reads things in brackets with commas between them. The context, such as ` in operand list`,
    /// is for errors.
    fn list_in(
        &mut self,
        brackets: Brackets,
        context: &str,
        each: impl FnMut(&mut Self) -> Checked,
    ) -> Checked {
        let (open, close) = brackets.marks();
        self.text.expect(open, &format!("expected '{open}'{context}"))?;
        if self.text.accept(close) {
            return Ok(());
        }
        self.list(each)?;
        self.text.expect(close, &format!("expected '{close}'{context}"))
    }
    /// Reads `(%a, %b)`: names for arguments of a region.
    pub fn arguments(&mut self) -> Checked<Vec<Argument<'a>>> {
        let mut args = Vec::new();
        self.list_in(Brackets::Round, " in argument list", |r| {
            r.argument(false).map(|arg| args.push(arg))
        })?;
        Ok(args)
    }
    /// Reads `(%a, %b)`: operands, of which there have to be as many as this if it is given.
    pub fn operands_in(&mut self, count: Option<usize>) -> Checked<Vec<Operand<'a>>> {
        let at = self.text.place();
        let mut operands = Vec::new();
        self.list_in(Brackets::Round, " in operand list", |r| {
            r.operand().map(|operand| operands.push(operand))
        })?;
        match count {
            Some(count) if count != operands.len() => {
                self.text.refuse_at(at, format!("expected {count} operands"))
            }
            _ => Ok(operands),
        }
    }
    /// Reads `(%arg = %value)`, if it is there.
    pub fn optional_assignments(&mut self) -> Checked<Option<Assignments<'a>>> {
        if !self.text.accept("(") {
            return Ok(None);
        }
        let mut all = Assignments::default();
        if self.text.accept(")") {
            return Ok(Some(all));
        }
        self.list(|r| {
            all.args.push(r.argument(false)?);
            r.text.literal("=")?;
            all.values.push(r.operand()?);
            Ok(())
        })?;
        self.text.expect(")", "expected ',' or ')'")?;
        Ok(Some(all))
    }
    /// Reads `(%arg = %value)`.
    pub fn assignments(&mut self) -> Checked<Assignments<'a>> {
        let at = self.text.place();
        match self.optional_assignments()? {
            Some(all) => Ok(all),
            None => self.text.refuse_at(at, "expected '('"),
        }
    }
    /// Reads `(4, %n)`: numbers, of which some are values.
    pub fn index_list(&mut self, brackets: Brackets) -> Checked<IndexList<'a>> {
        let mut all = IndexList::default();
        let read = self.list_in(brackets, " in dynamic index list", |r| {
            let is_value = r.sees_value();
            if is_value {
                all.values.push(r.operand()?);
            }
            all.numbers.push(if is_value { DYNAMIC } else { r.text.integer()? });
            Ok(())
        });
        let also = |mut error: Box<Diagnostic>| {
            error.more.push(*self.refuse_op("expected SSA value or integer"));
            error
        };
        read.map_err(also)?;
        Ok(all)
    }
    /// Finds the values that names stand for, all of one type.
    pub fn resolve_each(
        &mut self,
        operands: &[Operand<'a>],
        ty: Type,
        into: &mut ParsedOp,
    ) -> Checked {
        for &operand in operands {
            into.operands.push(self.resolve(operand, ty)?);
        }
        Ok(())
    }
}

impl Printer<'_> {
    /// Writes `(%arg = %value)` after a text, or nothing if there are no values.
    pub fn assignments(
        &mut self,
        before: &str,
        args: &[ValueId],
        values: impl ExactSizeIterator<Item = ValueId>,
    ) {
        if values.len() == 0 {
            return;
        }
        self.text(before);
        self.text("(");
        self.list(args.iter().zip(values), |p, (&arg, value)| {
            p.value(arg);
            p.text(" = ");
            p.value(value);
        });
        self.text(")");
    }
    /// Writes `(4, %n)`. The values take the places that are [`DYNAMIC`].
    pub fn index_list(
        &mut self,
        brackets: Brackets,
        numbers: &[i64],
        mut values: impl Iterator<Item = ValueId>,
    ) {
        let (open, close) = brackets.marks();
        self.text(open);
        self.list(numbers, |p, &number| {
            match (number == DYNAMIC).then(|| values.next()).flatten() {
                Some(value) => p.value(value),
                None => p.text(&number.to_string()),
            }
        });
        self.text(close);
    }
    /// Writes ` -> i32` or ` -> (i32, f32)`, or nothing if there are no types.
    pub fn optional_results(&mut self, types: impl ExactSizeIterator<Item = Type> + Clone) {
        if types.len() > 0 {
            self.text(" -> ");
            self.results(types);
        }
    }
    /// Writes the results of a function type: one alone, or any number in brackets.
    pub(super) fn results(&mut self, types: impl ExactSizeIterator<Item = Type> + Clone) {
        let cx = self.context();
        let is_function = |ty| matches!(cx.type_data(ty), TypeData::Function { .. });
        match types.clone().next() {
            Some(ty) if types.len() == 1 && !is_function(ty) => self.ty(ty),
            _ => {
                self.text("(");
                self.types(types);
                self.text(")");
            }
        }
    }
}
