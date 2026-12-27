//! Reads affine maps and sets, by the grammar of `mlir/lib/AsmParser/AffineParser.cpp` in LLVM
//! 23.1.4.

use super::lex::Kind;
use super::read::{Brackets, Reader, u64_value};
use crate::affine::{AffineExpr, AffineMap, AffineOp, IntegerSet};
use crate::location::Checked;

/// Deeper expressions could use up the stack where they are printed.
const MAX_EXPR_DEPTH: usize = 256;

/// The names of the dimensions and symbols.
type Names<'a> = Vec<(&'a str, AffineExpr)>;

impl<'a> Reader<'a> {
    /// Reads `(d0)[s0] -> (d0 + s0)`.
    pub fn affine_map(&mut self) -> Checked<AffineMap> {
        let at = self.token.start;
        let (names, dims, symbols) = self.affine_names()?;
        if !self.accept("->") {
            self.expect(":", "expected '->' or ':'")?;
            self.constraints(&names)?;
            return self.fail_at(at, "expected AffineMap, but got IntegerSet");
        }
        let results = self.map_results(&names)?.into();
        Ok(AffineMap { dims, symbols, results })
    }
    /// Reads `(d0)[s0] : (d0 - s0 >= 0)`.
    pub fn integer_set(&mut self) -> Checked<IntegerSet> {
        let at = self.token.start;
        let (names, dims, symbols) = self.affine_names()?;
        if self.accept("->") {
            self.map_results(&names)?;
            return self.fail_at(at, "expected IntegerSet, but got AffineMap");
        }
        self.expect(":", "expected '->' or ':'")?;
        let constraints = self.constraints(&names)?.into();
        Ok(IntegerSet { dims, symbols, constraints })
    }
    fn affine_names(&mut self) -> Checked<(Names<'a>, u32, u32)> {
        let (mut names, mut dims, mut symbols) = (Names::new(), 0, 0);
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
        if names.iter().any(|entry| entry.0 == name) {
            return self.fail(format!("redefinition of identifier '{name}'"));
        }
        self.advance();
        names.push((name, expr));
        Ok(())
    }
    fn map_results(&mut self, names: &Names<'a>) -> Checked<Vec<AffineExpr>> {
        let mut results = Vec::new();
        self.list_in(Brackets::Round, " in affine map range", |r| {
            r.affine_sum(names).map(|expr| results.push(expr))
        })?;
        Ok(results)
    }
    fn constraints(&mut self, names: &Names<'a>) -> Checked<Vec<(AffineExpr, bool)>> {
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
    fn affine_sum(&mut self, names: &Names<'a>) -> Checked<AffineExpr> {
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
    fn affine_product(&mut self, names: &Names<'a>, first: AffineExpr) -> Checked<AffineExpr> {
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
    fn affine_operand(&mut self, names: &Names<'a>, has_left: bool) -> Checked<AffineExpr> {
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
                r.expect(")", "expected ')'")?;
                Ok(expr)
            }
            Kind::Mark("-") => {
                r.advance();
                let operand = r.affine_operand(names, has_left)?;
                Ok(AffineExpr::Constant(-1) * operand)
            }
            Kind::Percent => r.wrong_token("unexpected ssa identifier"),
            _ if r.sees_word() => {
                let name = r.spelling();
                let Some(entry) = names.iter().find(|entry| entry.0 == name) else {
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
    fn not_too_deep(&self, expr: AffineExpr) -> Checked<AffineExpr> {
        if expr.depth() > MAX_EXPR_DEPTH {
            return self.fail(format!("nested more than {MAX_EXPR_DEPTH} levels deep"));
        }
        Ok(expr)
    }
}
