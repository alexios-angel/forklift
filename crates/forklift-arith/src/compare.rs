//! Comparing a whole number that was made a floating-point number with a constant.
//!
//! This follows `CmpFIntToFPConst` in `mlir/lib/Dialect/Arith/IR/ArithOps.cpp` of LLVM 23.1.4.

use std::cmp::Ordering;

use forklift_ir::float::Float;
use forklift_ir::int::Int;

use crate::ops::{CmpFPredicate, CmpIPredicate};

/// What is asked about two numbers, both of which are numbers.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Relation {
    Equal,
    Other,
    Less,
    LessOrEqual,
    Greater,
    GreaterOrEqual,
}

impl Relation {
    /// Whether it holds for any number and one that is larger than all, or smaller than all.
    fn holds_beyond(self, is_larger: bool) -> bool {
        match self {
            Self::Equal => false,
            Self::Other => true,
            Self::Less | Self::LessOrEqual => is_larger,
            Self::Greater | Self::GreaterOrEqual => !is_larger,
        }
    }
    fn of_ints(self, signed: bool) -> CmpIPredicate {
        match (self, signed) {
            (Self::Equal, _) => CmpIPredicate::Eq,
            (Self::Other, _) => CmpIPredicate::Ne,
            (Self::Less, true) => CmpIPredicate::Slt,
            (Self::Less, false) => CmpIPredicate::Ult,
            (Self::LessOrEqual, true) => CmpIPredicate::Sle,
            (Self::LessOrEqual, false) => CmpIPredicate::Ule,
            (Self::Greater, true) => CmpIPredicate::Sgt,
            (Self::Greater, false) => CmpIPredicate::Ugt,
            (Self::GreaterOrEqual, true) => CmpIPredicate::Sge,
            (Self::GreaterOrEqual, false) => CmpIPredicate::Uge,
        }
    }
}

/// A whole number is never a NaN, so whether a comparison is ordered decides nothing else.
fn relation(predicate: CmpFPredicate) -> Result<Relation, bool> {
    use CmpFPredicate as P;
    Ok(match predicate {
        P::False | P::Uno => return Err(false),
        P::True | P::Ord => return Err(true),
        P::Oeq | P::Ueq => Relation::Equal,
        P::One | P::Une => Relation::Other,
        P::Olt | P::Ult => Relation::Less,
        P::Ole | P::Ule => Relation::LessOrEqual,
        P::Ogt | P::Ugt => Relation::Greater,
        P::Oge | P::Uge => Relation::GreaterOrEqual,
    })
}

/// Whether rounding a whole number to the format of the limit can change how the two compare.
fn rounding_matters(limit: Float, width: u32, signed: bool) -> bool {
    let digits = limit.kind().digits();
    if width <= digits {
        return false;
    }
    let value_bits = i64::from(if signed { width - 1 } else { width });
    if limit.is_infinite() {
        // A large number could become an infinity.
        return i64::from(limit.kind().exponents().1) < value_bits;
    }
    limit.exponent().is_some_and(|exponent| {
        i64::from(digits) <= exponent.into() && i64::from(exponent) <= value_bits
    })
}

/// The comparison of whole numbers that says the same as one with a floating-point constant on the
/// right: a predicate and its right side, or what always comes out. `None` if there is none.
pub fn int_compared_as_float(
    predicate: CmpFPredicate,
    limit: Float,
    width: u32,
    signed: bool,
) -> Option<Result<(CmpIPredicate, Int), bool>> {
    if limit.is_nan() || width == 0 || rounding_matters(limit, width, signed) {
        return None;
    }
    let relation = match relation(predicate) {
        Ok(relation) => relation,
        Err(always) => return Some(Err(always)),
    };
    let (least, greatest) = if signed {
        let least = Int::min_signed(width);
        (least.clone(), least.not())
    } else {
        (Int::new(width, 0), Int::new(width, -1))
    };
    let as_float = |value: &Int| Float::from_int(limit.kind(), value, signed);
    if as_float(&greatest)?.compare(limit) == Some(Ordering::Less) {
        return Some(Err(relation.holds_beyond(true)));
    }
    if as_float(&least)?.compare(limit) == Some(Ordering::Greater) {
        return Some(Err(relation.holds_beyond(false)));
    }
    let cut = limit.to_int(width, signed)?;
    let is_whole = limit.is_zero() || as_float(&cut)?.compare(limit) == Some(Ordering::Equal);
    if is_whole {
        return Some(Ok((relation.of_ints(signed), cut)));
    }
    // The limit was cut towards zero, so it is now on the other side of some numbers.
    let relation = match (relation, limit.is_negative()) {
        (Relation::Equal, _) => return Some(Err(false)),
        (Relation::Other, _) => return Some(Err(true)),
        (Relation::Less | Relation::LessOrEqual, true) => Relation::Less,
        (Relation::Less | Relation::LessOrEqual, false) => Relation::LessOrEqual,
        (Relation::Greater | Relation::GreaterOrEqual, true) => Relation::GreaterOrEqual,
        (Relation::Greater | Relation::GreaterOrEqual, false) => Relation::Greater,
    };
    Some(Ok((relation.of_ints(signed), cut)))
}
