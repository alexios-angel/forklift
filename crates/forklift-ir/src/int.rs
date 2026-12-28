//! Whole numbers of a fixed number of bits, which wrap around as the ones in a processor do.

use std::cmp::Ordering;
use std::fmt;

use num_bigint::{BigInt, BigUint, Sign};

/// A number of `width` bits. It has no sign of its own: the user says how to read it.
#[derive(Clone, PartialEq, Eq, Hash)]
pub struct Int {
    width: u32,
    bits: Bits,
}

/// Numbers of up to 64 bits are always `Small`, and wider ones always `Big`.
#[derive(Clone, PartialEq, Eq, Hash)]
enum Bits {
    Small(u64),
    Big(Box<BigUint>),
}

fn low(width: u32, bits: u64) -> u64 {
    if width >= 64 { bits } else { bits & ((1 << width) - 1) }
}

impl Int {
    /// The low `width` bits of `value`, whose sign is carried on into higher bits.
    #[must_use]
    pub fn new(width: u32, value: i64) -> Self {
        if width <= 64 {
            return Self::from_u64(width, value.cast_unsigned());
        }
        Self::from_big(width, &BigInt::from(value))
    }
    /// The low `width` bits of `value`; higher bits are zero.
    #[must_use]
    pub fn from_u64(width: u32, value: u64) -> Self {
        if width <= 64 {
            return Self { width, bits: Bits::Small(low(width, value)) };
        }
        Self { width, bits: Bits::Big(Box::new(BigUint::from(value))) }
    }
    /// The low `width` bits of `value`.
    #[must_use]
    pub fn from_u128(width: u32, value: u128) -> Self {
        Self::from_unsigned(width, BigUint::from(value))
    }
    fn from_unsigned(width: u32, value: BigUint) -> Self {
        if width <= 64 {
            return Self::from_u64(width, value.iter_u64_digits().next().unwrap_or(0));
        }
        let cut = if value.bits() > u64::from(width) {
            value & ((BigUint::from(1u8) << width) - 1u8)
        } else {
            value
        };
        Self { width, bits: Bits::Big(Box::new(cut)) }
    }
    /// The low `width` bits of a signed number of any size.
    #[must_use]
    pub fn from_big(width: u32, value: &BigInt) -> Self {
        if value.sign() == Sign::Minus {
            let one = BigUint::from(1u8) << width;
            let rest = value.magnitude() % &one;
            return Self::from_unsigned(width, one - rest);
        }
        Self::from_unsigned(width, value.magnitude().clone())
    }
    /// Reads digits. `None` when a character is no digit of the base.
    #[must_use]
    pub fn parse(digits: &str) -> Option<BigUint> {
        let (digits, base) = digits.strip_prefix("0x").map_or((digits, 10), |rest| (rest, 16));
        BigUint::parse_bytes(digits.as_bytes(), base)
    }
    /// The number of bits.
    #[must_use]
    pub fn width(&self) -> u32 {
        self.width
    }
    /// The number read without a sign.
    #[must_use]
    pub fn unsigned(&self) -> BigUint {
        match &self.bits {
            Bits::Small(bits) => BigUint::from(*bits),
            Bits::Big(bits) => (**bits).clone(),
        }
    }
    /// The number read with a sign.
    #[must_use]
    pub fn signed(&self) -> BigInt {
        if let Bits::Small(_) = self.bits {
            return BigInt::from(self.as_i64().unwrap_or(0));
        }
        let value = BigInt::from(self.unsigned());
        if self.is_negative() { value - (BigInt::from(1u8) << self.width) } else { value }
    }
    /// Whether the top bit is set.
    #[must_use]
    pub fn is_negative(&self) -> bool {
        match &self.bits {
            Bits::Small(bits) => self.width > 0 && bits >> (self.width - 1) & 1 == 1,
            Bits::Big(bits) => bits.bit(u64::from(self.width) - 1),
        }
    }
    /// The number read with a sign, if it fits.
    #[must_use]
    pub fn as_i64(&self) -> Option<i64> {
        match &self.bits {
            Bits::Small(_) if self.width == 0 => Some(0),
            Bits::Small(bits) => {
                let shift = 64 - self.width;
                Some((bits << shift).cast_signed() >> shift)
            }
            Bits::Big(_) => i64::try_from(self.signed()).ok(),
        }
    }
    /// The number read without a sign, if it fits.
    #[must_use]
    pub fn as_u64(&self) -> Option<u64> {
        match &self.bits {
            Bits::Small(bits) => Some(*bits),
            Bits::Big(bits) => u64::try_from(&**bits).ok(),
        }
    }
    /// The low 128 bits.
    #[must_use]
    pub fn low_u128(&self) -> u128 {
        match &self.bits {
            Bits::Small(bits) => u128::from(*bits),
            Bits::Big(bits) => {
                let mut digits = bits.iter_u64_digits();
                let low = u128::from(digits.next().unwrap_or(0));
                low | u128::from(digits.next().unwrap_or(0)) << 64
            }
        }
    }
    /// Whether every bit is zero.
    #[must_use]
    pub fn is_zero(&self) -> bool {
        self.as_u64() == Some(0)
    }
    /// Whether the number is one.
    #[must_use]
    pub fn is_one(&self) -> bool {
        self.as_u64() == Some(1)
    }
    /// Whether every bit is one. True of a number without bits.
    #[must_use]
    pub fn is_all_ones(&self) -> bool {
        match &self.bits {
            Bits::Small(bits) => *bits == low(self.width, u64::MAX),
            Bits::Big(bits) => bits.count_ones() == u64::from(self.width),
        }
    }
    /// Whether this is the smallest signed number of its width.
    #[must_use]
    pub fn is_min_signed(&self) -> bool {
        *self == Self::min_signed(self.width)
    }
    /// Whether this is the largest signed number of its width.
    #[must_use]
    pub fn is_max_signed(&self) -> bool {
        *self == Self::min_signed(self.width).not()
    }
    /// The smallest signed number of a width.
    #[must_use]
    pub fn min_signed(width: u32) -> Self {
        if width == 0 {
            return Self::new(0, 0);
        }
        Self::from_unsigned(width, BigUint::from(1u8) << (width - 1))
    }
    /// The bytes, lowest first.
    #[must_use]
    pub fn to_bytes(&self) -> Vec<u8> {
        let mut bytes = self.unsigned().to_bytes_le();
        bytes.resize(self.width.div_ceil(8) as usize, 0);
        bytes
    }
    /// Reads bytes, lowest first.
    #[must_use]
    pub fn from_bytes(width: u32, bytes: &[u8]) -> Self {
        Self::from_unsigned(width, BigUint::from_bytes_le(bytes))
    }

    /// Gives the number more or fewer bits; new ones copy the sign.
    #[must_use]
    pub fn sign_extend_or_cut(&self, width: u32) -> Self {
        match (&self.bits, self.as_i64()) {
            (Bits::Small(_), Some(value)) => Self::new(width, value),
            _ => Self::from_big(width, &self.signed()),
        }
    }
    /// Gives the number more or fewer bits; new ones are zero.
    #[must_use]
    pub fn zero_extend_or_cut(&self, width: u32) -> Self {
        match &self.bits {
            Bits::Small(bits) => Self::from_u64(width, *bits),
            Bits::Big(bits) => Self::from_unsigned(width, (**bits).clone()),
        }
    }

    fn wrap(&self, other: &Self, small: fn(u64, u64) -> u64, big: BigOp) -> Self {
        debug_assert_eq!(self.width, other.width);
        match (&self.bits, &other.bits) {
            (Bits::Small(a), Bits::Small(b)) => Self::from_u64(self.width, small(*a, *b)),
            _ => Self::from_big(self.width, &big(self.unsigned().into(), other.unsigned().into())),
        }
    }
    /// The sum, wrapped.
    #[must_use]
    pub fn add(&self, other: &Self) -> Self {
        self.wrap(other, u64::wrapping_add, |a, b| a + b)
    }
    /// The difference, wrapped.
    #[must_use]
    pub fn sub(&self, other: &Self) -> Self {
        self.wrap(other, u64::wrapping_sub, |a, b| a - b)
    }
    /// The product, wrapped.
    #[must_use]
    pub fn mul(&self, other: &Self) -> Self {
        self.wrap(other, u64::wrapping_mul, |a, b| a * b)
    }
    /// The bits that both have.
    #[must_use]
    pub fn and(&self, other: &Self) -> Self {
        self.wrap(other, |a, b| a & b, |a, b| a & b)
    }
    /// The bits that either has.
    #[must_use]
    pub fn or(&self, other: &Self) -> Self {
        self.wrap(other, |a, b| a | b, |a, b| a | b)
    }
    /// The bits that one of them has.
    #[must_use]
    pub fn xor(&self, other: &Self) -> Self {
        self.wrap(other, |a, b| a ^ b, |a, b| a ^ b)
    }
    /// Every bit turned over.
    #[must_use]
    pub fn not(&self) -> Self {
        self.xor(&Self::new(self.width, -1))
    }
    /// Zero minus the number.
    #[must_use]
    pub fn neg(&self) -> Self {
        Self::new(self.width, 0).sub(self)
    }

    /// The quotient without signs. `None` for a division by zero.
    #[must_use]
    pub fn div_unsigned(&self, other: &Self) -> Option<Self> {
        (!other.is_zero()).then(|| self.wrap(other, |a, b| a / b, |a, b| a / b))
    }
    /// The remainder without signs. `None` for a division by zero.
    #[must_use]
    pub fn rem_unsigned(&self, other: &Self) -> Option<Self> {
        (!other.is_zero()).then(|| self.wrap(other, |a, b| a % b, |a, b| a % b))
    }
    /// The signed quotient, rounded towards zero. `None` for a division by zero or an overflow.
    #[must_use]
    pub fn div_signed(&self, other: &Self) -> Option<Self> {
        if other.is_zero() || self.is_min_signed() && other.is_all_ones() {
            return None;
        }
        Some(Self::from_big(self.width, &(self.signed() / other.signed())))
    }
    /// The signed remainder, with the sign of `self`. `None` for a division by zero.
    #[must_use]
    pub fn rem_signed(&self, other: &Self) -> Option<Self> {
        let rest = (!other.is_zero()).then(|| self.signed() % other.signed())?;
        Some(Self::from_big(self.width, &rest))
    }

    /// The bits of the signed product that [`Int::mul`] drops.
    #[must_use]
    pub fn mul_high_signed(&self, other: &Self) -> Self {
        Self::from_big(self.width, &((self.signed() * other.signed()) >> self.width))
    }
    /// The bits of the product without signs that [`Int::mul`] drops.
    #[must_use]
    pub fn mul_high_unsigned(&self, other: &Self) -> Self {
        let product = BigInt::from(self.unsigned() * other.unsigned());
        Self::from_big(self.width, &(product >> self.width))
    }

    /// How far to shift, when that is less than the width.
    fn distance(&self, by: &Self) -> Option<u32> {
        by.as_u64().and_then(|by| u32::try_from(by).ok()).filter(|&by| by < self.width)
    }
    /// Shifted to higher bits. `None` when it is shifted by the whole width or more.
    #[must_use]
    pub fn shl(&self, by: &Self) -> Option<Self> {
        let by = self.distance(by)?;
        Some(match &self.bits {
            Bits::Small(bits) => Self::from_u64(self.width, bits << by),
            Bits::Big(bits) => Self::from_unsigned(self.width, &**bits << by),
        })
    }
    /// Shifted to lower bits, filled with zeros. `None` as for [`Int::shl`].
    #[must_use]
    pub fn shr_unsigned(&self, by: &Self) -> Option<Self> {
        let by = self.distance(by)?;
        Some(match &self.bits {
            Bits::Small(bits) => Self::from_u64(self.width, bits >> by),
            Bits::Big(bits) => Self::from_unsigned(self.width, &**bits >> by),
        })
    }
    /// Shifted to lower bits, filled with the sign. `None` as for [`Int::shl`].
    #[must_use]
    pub fn shr_signed(&self, by: &Self) -> Option<Self> {
        let by = self.distance(by)?;
        // BigInt shifts round towards minus infinity, as a processor's do.
        Some(Self::from_big(self.width, &(self.signed() >> by)))
    }

    /// Compares without signs.
    #[must_use]
    pub fn cmp_unsigned(&self, other: &Self) -> Ordering {
        match (&self.bits, &other.bits) {
            (Bits::Small(a), Bits::Small(b)) => a.cmp(b),
            _ => self.unsigned().cmp(&other.unsigned()),
        }
    }
    /// Compares with signs.
    #[must_use]
    pub fn cmp_signed(&self, other: &Self) -> Ordering {
        self.signed().cmp(&other.signed())
    }
}

type BigOp = fn(BigInt, BigInt) -> BigInt;

impl fmt::Debug for Int {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}:{}", self.signed(), self.width)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use proptest::prelude::*;

    /// The same sum on 64 and on 100 bits has to agree in the low bits, whichever way it is kept.
    fn same(a: i64, b: i64, op: fn(&Int, &Int) -> Int) {
        let small = op(&Int::new(64, a), &Int::new(64, b));
        let big = op(&Int::new(100, a), &Int::new(100, b));
        assert_eq!(small, big.zero_extend_or_cut(64));
    }

    proptest! {
        #[test]
        fn small_and_big_agree(a: i64, b: i64) {
            for op in [Int::add, Int::sub, Int::mul, Int::and, Int::or, Int::xor] {
                same(a, b, op);
            }
            let (x, y) = (Int::new(100, a), Int::new(100, b));
            prop_assert_eq!(x.cmp_signed(&y), a.cmp(&b));
            prop_assert_eq!(x.as_i64(), Some(a));
            if b != 0 {
                let quotient = x.div_signed(&y).unwrap();
                prop_assert_eq!(quotient.signed(), BigInt::from(a) / BigInt::from(b));
            }
            prop_assert_eq!(Int::from_bytes(100, &x.to_bytes()), x);
        }
    }

    #[test]
    fn edges() {
        let smallest = Int::min_signed(8);
        assert_eq!(smallest.as_i64(), Some(-128));
        assert_eq!(smallest.div_signed(&Int::new(8, -1)), None);
        assert_eq!(smallest.rem_signed(&Int::new(8, -1)), Some(Int::new(8, 0)));
        assert_eq!(Int::new(8, 1).shl(&Int::new(8, 8)), None);
        assert_eq!(Int::new(8, -2).shr_signed(&Int::new(8, 1)), Some(Int::new(8, -1)));
        assert_eq!(Int::new(100, -2).shr_signed(&Int::new(100, 1)), Some(Int::new(100, -1)));
        let (a, b) = (Int::new(8, -2), Int::new(8, 3));
        assert_eq!(a.mul_high_signed(&b), Int::new(8, -1));
        assert_eq!(a.mul_high_unsigned(&b), Int::new(8, 2));
        assert!(Int::new(0, 0).is_zero() && !Int::new(0, 0).is_negative());
        assert!(Int::new(70, -1).is_all_ones() && Int::new(70, -1).is_negative());
    }
}
