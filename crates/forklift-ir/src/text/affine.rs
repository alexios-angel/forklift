//! Reads affine maps and sets, by the grammar of `mlir/lib/AsmParser/AffineParser.cpp` in LLVM
//! 23.1.4.

use super::lex::Kind;
use super::read::{Brackets, Reader, u64_value};
use crate::affine::{AffineExpr, AffineMap, AffineOp, IntegerSet};
use crate::location::Checked;

/// Deeper expressions could use up the stack where they are printed.
const MAX_EXPR_DEPTH: usize = 256;

/// What the names in an expression stand for.
#[derive(Default)]
struct Names<'a> {
    known: Vec<(&'a str, AffineExpr)>,
    /// Where each value was named first, if the names are those of values.
    values: Option<Vec<usize>>,
}

impl<'a> Reader<'a> {
    /// Reads `(d0)[s0] -> (d0 + s0)`.
    pub fn affine_map(&mut self) -> Checked<AffineMap> {
        let at = self.token.start;
        let (mut names, dims, symbols) = self.affine_names()?;
        if !self.accept("->") {
            self.expect(":", "expected '->' or ':'")?;
            self.constraints(&mut names)?;
            return self.fail_at(at, "expected AffineMap, but got IntegerSet");
        }
        let results = self.map_results(Brackets::Round, &mut names)?.into();
        Ok(AffineMap { dims, symbols, results })
    }
    /// Reads `[%i + 1, %j]`. Each value is a symbol of the map, and where it is named first is given
    /// in the order of the symbols.
    ///
    /// # Errors
    /// What is wrong with the text.
    pub fn affine_map_of_values(&mut self) -> Checked<(AffineMap, Vec<usize>)> {
        let mut names = Names { values: Some(Vec::new()), ..Names::default() };
        let results = self.map_results(Brackets::Square, &mut names)?.into();
        let values = names.values.unwrap_or_default();
        let symbols = u32::try_from(values.len()).expect("fewer than the text has bytes");
        Ok((AffineMap { dims: 0, symbols, results }, values))
    }
    /// Reads `(d0)[s0] : (d0 - s0 >= 0)`.
    pub fn integer_set(&mut self) -> Checked<IntegerSet> {
        let at = self.token.start;
        let (mut names, dims, symbols) = self.affine_names()?;
        if self.accept("->") {
            self.map_results(Brackets::Round, &mut names)?;
            return self.fail_at(at, "expected IntegerSet, but got AffineMap");
        }
        self.expect(":", "expected '->' or ':'")?;
        let constraints = self.constraints(&mut names)?.into();
        Ok(IntegerSet { dims, symbols, constraints })
    }
    fn affine_names(&mut self) -> Checked<(Names<'a>, u32, u32)> {
        let (mut names, mut dims, mut symbols) = (Names::default(), 0, 0);
        self.list_in(Brackets::Round, " in dimensional identifier list", |r| {
            dims += 1;
            r.affine_name(&mut names, AffineExpr::Dim(dims - 1))
        })?;
        if self.sees("[") {
            self.list_in(Brackets::Square, " in symbol list", |r| {
                symbols += 1;
                r.affine_name(&mut names, AffineExpr::Symbol(symbols - 1))
            })?;
        }
        Ok((names, dims, symbols))
    }
    fn affine_name(&mut self, names: &mut Names<'a>, expr: AffineExpr) -> Checked {
        if !self.sees_word() {
            return self.wrong_token("expected bare identifier");
        }
        let name = self.spelling();
        if names.known.iter().any(|entry| entry.0 == name) {
            return self.fail(format!("redefinition of identifier '{name}'"));
        }
        self.advance();
        names.known.push((name, expr));
        Ok(())
    }
    fn map_results(
        &mut self,
        brackets: Brackets,
        names: &mut Names<'a>,
    ) -> Checked<Vec<AffineExpr>> {
        let mut results = Vec::new();
        self.list_in(brackets, " in affine map range", |r| {
            r.affine_sum(names).map(|expr| results.push(expr))
        })?;
        Ok(results)
    }
    fn constraints(&mut self, names: &mut Names<'a>) -> Checked<Vec<(AffineExpr, bool)>> {
        let mut constraints = Vec::new();
        self.list_in(Brackets::Round, " in integer set constraint list", |r| {
            let left = r.affine_sum(names)?;
            let mark = [">", "<", "="].into_iter().find(|mark| r.accept(mark));
            let Some(mark) = mark.filter(|_| r.accept("=")) else {
                return r.fail(
                    "expected '== affine-expr' or '>= affine-expr' at end of affine constraint",
                );
            };
            let right = r.affine_sum(names)?;
            constraints.push(match mark {
                "<" => (right - left, false),
                _ => (left - right, mark == "="),
            });
            Ok(())
        })?;
        if constraints.is_empty() {
            constraints.push((AffineExpr::Constant(0), true));
        }
        Ok(constraints)
    }
    /// Reads a sum of products.
    fn affine_sum(&mut self, names: &mut Names<'a>) -> Checked<AffineExpr> {
        let first = self.affine_operand(names, false)?;
        let mut sum = self.affine_product(names, first)?;
        loop {
            let minus = self.sees("-");
            if !minus && !self.sees("+") {
                return Ok(sum);
            }
            self.advance();
            let next = self.affine_operand(names, true)?;
            let next = self.affine_product(names, next)?;
            sum = self.not_too_deep(if minus { sum - next } else { sum + next })?;
        }
    }
    /// Reads the rest of a product.
    fn affine_product(&mut self, names: &mut Names<'a>, first: AffineExpr) -> Checked<AffineExpr> {
        let mut product = first;
        loop {
            let at = self.token.start;
            let (op, what) = match self.spelling() {
                "*" => (AffineOp::Mul, ""),
                "floordiv" => (AffineOp::FloorDiv, "floordiv"),
                "ceildiv" => (AffineOp::CeilDiv, "ceildiv"),
                "mod" => (AffineOp::Mod, "mod"),
                _ => return Ok(product),
            };
            self.advance();
            let factor = self.affine_operand(names, true)?;
            let is_known = factor.is_symbolic_or_constant();
            if op == AffineOp::Mul && !product.is_symbolic_or_constant() && !is_known {
                let message = "non-affine expression: at least one of the multiply operands has to \
                               be either a constant or symbolic";
                return self.fail_at(at, message);
            }
            if op != AffineOp::Mul && !is_known {
                let message = format!(
                    "non-affine expression: right operand of {what} has to be either a constant \
                     or symbolic"
                );
                return self.fail_at(at, message);
            }
            product = self.not_too_deep(product.combine(op, factor))?;
        }
    }
    fn affine_operand(&mut self, names: &mut Names<'a>, has_left: bool) -> Checked<AffineExpr> {
        self.nested(|r| match r.token.kind {
            Kind::Integer => {
                let value = u64_value(r.spelling()).and_then(|value| i64::try_from(value).ok());
                let Some(value) = value else { return r.fail("constant too large for index") };
                r.advance();
                Ok(AffineExpr::Constant(value))
            }
            Kind::Mark("(") => {
                r.advance();
                if r.sees(")") {
                    return r.fail("no expression inside parentheses");
                }
                let expr = r.affine_sum(names)?;
                r.literal(")")?;
                Ok(expr)
            }
            Kind::Mark("-") => {
                r.advance();
                let operand = r.affine_operand(names, has_left)?;
                Ok(AffineExpr::Constant(-1) * operand)
            }
            Kind::Percent if names.values.is_none() => r.wrong_token("unexpected ssa identifier"),
            Kind::Percent => Ok(r.value_in_map(names)),
            _ if r.sees_word() && names.values.is_none() => {
                let name = r.spelling();
                let Some(entry) = names.known.iter().find(|entry| entry.0 == name) else {
                    return r.wrong_token("use of undeclared identifier");
                };
                r.advance();
                Ok(entry.1.clone())
            }
            _ if has_left => r.fail("missing right operand of binary operator"),
            Kind::Mark("+" | "*") => r.fail("missing left operand of binary operator"),
            _ => r.fail("expected affine expression"),
        })
    }
    /// The symbol for the value that is named next.
    fn value_in_map(&mut self, names: &mut Names<'a>) -> AffineExpr {
        let (name, place) = (self.spelling(), self.place());
        self.advance();
        if let Some(entry) = names.known.iter().find(|entry| entry.0 == name) {
            return entry.1.clone();
        }
        let values = names.values.get_or_insert_default();
        let symbol =
            AffineExpr::Symbol(u32::try_from(values.len()).expect("a text is short enough"));
        values.push(place);
        names.known.push((name, symbol.clone()));
        symbol
    }
    fn not_too_deep(&self, expr: AffineExpr) -> Checked<AffineExpr> {
        if expr.depth() > MAX_EXPR_DEPTH {
            return self.fail(format!("nested more than {MAX_EXPR_DEPTH} levels deep"));
        }
        Ok(expr)
    }
}
