//! Floating-point numbers of every format that MLIR knows, kept as their bits.
//!
//! The formats of 16 bits and more are computed by `rustc_apfloat`, a port of LLVM's `APFloat`. The
//! smaller ones are computed as `f64`, which holds each of their values exactly, and then rounded.

use std::cmp::Ordering;

pub use rustc_apfloat::Round;
use rustc_apfloat::ieee::{BFloat, Double, Half, Quad, Single, X87DoubleExtended};
use rustc_apfloat::{Float as _, FloatConvert, Status};

use crate::int::Int;

/// Which values a small format has besides the numbers.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Special {
    /// Infinities and many NaNs, as in IEEE 754.
    Ieee,
    /// No infinity, and a NaN whose bits are all ones.
    NanAllOnes,
    /// No infinity and no negative zero, whose bits are the NaN.
    NanNegativeZero,
    /// Numbers only.
    Finite,
}

/// The shape of a small format: `1 + exponent + fraction` bits, or no sign bit for `f8E8M0FNU`.
struct Small {
    exponent: u32,
    fraction: u32,
    bias: i32,
    special: Special,
}

macro_rules! formats {
    ($($(#[$doc:meta])* $name:ident $text:literal $bits:literal $($small:expr)?;)*) => {
        /// A floating-point format.
        #[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, PartialOrd, Ord)]
        pub enum FloatKind { $($(#[$doc])* $name,)* }
        impl FloatKind {
            /// All formats.
            pub const ALL: &[Self] = &[$(Self::$name),*];
            /// The name in MLIR's text.
            #[must_use]
            pub fn name(self) -> &'static str {
                match self { $(Self::$name => $text,)* }
            }
            /// The format with this name.
            #[must_use]
            pub fn from_name(name: &str) -> Option<Self> {
                match name { $($text => Some(Self::$name),)* _ => None }
            }
            /// The number of bits.
            #[must_use]
            pub fn bits(self) -> u32 {
                match self { $(Self::$name => $bits,)* }
            }
            fn small(self) -> Option<Small> {
                match self { $(Self::$name => formats!(@small $($small)?),)* }
            }
        }
    };
    (@small) => { None };
    (@small $small:expr) => { Some($small) };
}

const fn small(exponent: u32, fraction: u32, bias: i32, special: Special) -> Small {
    Small { exponent, fraction, bias, special }
}

formats! {
    /// 4 bits: 2 of exponent and 1 of fraction.
    F4E2M1FN "f4E2M1FN" 4 small(2, 1, 1, Special::Finite);
    /// 6 bits: 2 of exponent and 3 of fraction.
    F6E2M3FN "f6E2M3FN" 6 small(2, 3, 1, Special::Finite);
    /// 6 bits: 3 of exponent and 2 of fraction.
    F6E3M2FN "f6E3M2FN" 6 small(3, 2, 3, Special::Finite);
    /// 8 bits with infinities.
    F8E5M2 "f8E5M2" 8 small(5, 2, 15, Special::Ieee);
    /// 8 bits with infinities.
    F8E4M3 "f8E4M3" 8 small(4, 3, 7, Special::Ieee);
    /// 8 bits without infinities.
    F8E4M3FN "f8E4M3FN" 8 small(4, 3, 7, Special::NanAllOnes);
    /// 8 bits without infinities or a negative zero.
    F8E5M2FNUZ "f8E5M2FNUZ" 8 small(5, 2, 16, Special::NanNegativeZero);
    /// 8 bits without infinities or a negative zero.
    F8E4M3FNUZ "f8E4M3FNUZ" 8 small(4, 3, 8, Special::NanNegativeZero);
    /// 8 bits without infinities or a negative zero.
    F8E4M3B11FNUZ "f8E4M3B11FNUZ" 8 small(4, 3, 11, Special::NanNegativeZero);
    /// 8 bits with infinities.
    F8E3M4 "f8E3M4" 8 small(3, 4, 3, Special::Ieee);
    /// 8 bits that are all exponent: a power of two.
    F8E8M0FNU "f8E8M0FNU" 8 small(8, 0, 127, Special::NanAllOnes);
    /// Google's 16-bit "brain" format.
    Bf16 "bf16" 16;
    /// IEEE half precision.
    F16 "f16" 16;
    /// Nvidia's 19-bit format.
    Tf32 "tf32" 19 small(8, 10, 127, Special::Ieee);
    /// IEEE single precision.
    F32 "f32" 32;
    /// IEEE double precision.
    F64 "f64" 64;
    /// The x87's extended precision.
    F80 "f80" 80;
    /// IEEE quadruple precision.
    F128 "f128" 128;
}

impl Small {
    fn has_sign(&self) -> bool {
        self.fraction != 0
    }
    fn nan(&self) -> u64 {
        let ones = (1 << (self.exponent + self.fraction)) - 1;
        match self.special {
            Special::NanNegativeZero => 1 << (self.exponent + self.fraction),
            Special::NanAllOnes => ones,
            // A quiet NaN has the top bit of its fraction set.
            Special::Ieee => (ones >> self.fraction << self.fraction) | 1 << (self.fraction - 1),
            Special::Finite => 1 << (self.exponent + self.fraction),
        }
    }
    /// The bits of the largest number.
    fn largest(&self) -> u64 {
        let ones = (1 << (self.exponent + self.fraction)) - 1;
        match self.special {
            Special::Ieee => (ones >> self.fraction << self.fraction) - 1,
            Special::NanAllOnes => ones - 1,
            Special::NanNegativeZero | Special::Finite => ones,
        }
    }
    fn decode(&self, bits: u64) -> f64 {
        let size = self.exponent + self.fraction;
        let (sign, rest) = (bits >> size & 1 == 1, bits & ((1 << size) - 1));
        let sign = sign && self.has_sign();
        let value = match self.special {
            Special::NanNegativeZero if sign && rest == 0 => return f64::NAN,
            Special::NanAllOnes if rest == self.nan() => f64::NAN,
            Special::Ieee if rest == self.largest() + 1 => f64::INFINITY,
            Special::Ieee if rest > self.largest() => f64::NAN,
            _ => self.magnitude(rest),
        };
        if sign { -value } else { value }
    }
    fn magnitude(&self, bits: u64) -> f64 {
        let (exponent, fraction) = (bits >> self.fraction, bits & ((1 << self.fraction) - 1));
        let step = |exponent: i32| f64::powi(2.0, exponent - self.fraction.cast_signed());
        // Both numbers are small, so neither conversion nor product loses anything.
        if exponent == 0 && self.has_sign() {
            fraction as f64 * step(1 - self.bias)
        } else {
            (fraction | 1 << self.fraction) as f64 * step(exponent as i32 - self.bias)
        }
    }
    /// The bits for a value over the largest one: that, infinity or what stands for it.
    fn encode_too_large(&self, sign: u64, value: f64) -> u64 {
        let largest = self.largest();
        let limit = self.magnitude(largest);
        let half_step = (limit - self.magnitude(largest - 1)) / 2.0;
        let rounds_down = value < limit + half_step
            || value == limit + half_step && largest & 1 == 0 && self.fraction != 0;
        match self.special {
            _ if rounds_down => sign | largest,
            Special::Finite => sign | largest,
            Special::Ieee => sign | (largest + 1),
            Special::NanAllOnes => sign | self.nan(),
            Special::NanNegativeZero => self.nan(),
        }
    }
    /// The bits of the nearest number; of two that are as near, the one with an even last bit.
    fn encode(&self, value: f64) -> u64 {
        let size = self.exponent + self.fraction;
        if value.is_nan() {
            return self.nan();
        }
        let sign = u64::from(value.is_sign_negative() && self.has_sign()) << size;
        let (value, largest) = (value.abs(), self.largest());
        if value > self.magnitude(largest) {
            return self.encode_too_large(sign, value);
        }
        // The magnitudes grow with the bits, so the neighbours are found by halving.
        let (mut below, mut above) = (0, largest);
        while above - below > 1 {
            let middle = u64::midpoint(below, above);
            if self.magnitude(middle) <= value { below = middle } else { above = middle }
        }
        let (down, up) = (value - self.magnitude(below), self.magnitude(above) - value);
        let bits = match down.total_cmp(&up) {
            Ordering::Less => below,
            Ordering::Greater => above,
            // Without a fraction, the last bit of the significand is always odd: go up.
            Ordering::Equal if self.fraction == 0 || below & 1 == 1 => above,
            Ordering::Equal => below,
        };
        if bits == 0 && self.special == Special::NanNegativeZero { 0 } else { sign | bits }
    }
}

/// Runs code for the format's type in `rustc_apfloat`, or for the shape of a small format.
macro_rules! dispatch {
    ($kind:expr, $T:ident => $body:expr, $small:ident => $other:expr) => {
        match $kind {
            FloatKind::F16 => {
                type $T = Half;
                $body
            }
            FloatKind::Bf16 => {
                type $T = BFloat;
                $body
            }
            FloatKind::F32 => {
                type $T = Single;
                $body
            }
            FloatKind::F64 => {
                type $T = Double;
                $body
            }
            FloatKind::F80 => {
                type $T = X87DoubleExtended;
                $body
            }
            FloatKind::F128 => {
                type $T = Quad;
                $body
            }
            _ => {
                let $small = $kind.small().expect("the others are above");
                $other
            }
        }
    };
}

/// A floating-point number: a format and its bits.
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
pub struct Float {
    kind: FloatKind,
    bits: u128,
}

/// A sum or another operation on two numbers.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum FloatOp {
    /// Addition.
    Add,
    /// Subtraction.
    Sub,
    /// Multiplication.
    Mul,
    /// Division.
    Div,
    /// The remainder of a division rounded towards zero.
    Rem,
}

impl Float {
    /// The number with these bits; the ones above the format's size are dropped.
    #[must_use]
    pub fn from_bits(kind: FloatKind, bits: u128) -> Self {
        let mask = u128::MAX >> (128 - kind.bits());
        Self { kind, bits: bits & mask }
    }
    /// The nearest number to an `f64`.
    #[must_use]
    pub fn from_f64(kind: FloatKind, value: f64) -> Self {
        if kind == FloatKind::F64 {
            // Converting would change the bits of a signalling NaN.
            return Self { kind, bits: value.to_bits().into() };
        }
        let bits = dispatch!(kind, T => convert::<Double, T>(Double::from_bits(value.to_bits().into()), Round::NearestTiesToEven).0.to_bits(),
            small => small.encode(value).into());
        Self { kind, bits }
    }
    /// The nearest `f64`.
    #[must_use]
    pub fn to_f64(self) -> f64 {
        if self.kind == FloatKind::F64 {
            return f64::from_bits(self.bits as u64);
        }
        let of = |double: Double| f64::from_bits(double.to_bits() as u64);
        let small_bits = self.bits as u64;
        dispatch!(self.kind, T => of(convert::<T, Double>(T::from_bits(self.bits), Round::NearestTiesToEven).0),
            small => small.decode(small_bits))
    }
    /// The format.
    #[must_use]
    pub fn kind(self) -> FloatKind {
        self.kind
    }
    /// The bits.
    #[must_use]
    pub fn bits(self) -> u128 {
        self.bits
    }
    /// Whether this is not a number.
    #[must_use]
    pub fn is_nan(self) -> bool {
        self.to_f64().is_nan()
    }
    /// Whether this is an infinity.
    #[must_use]
    pub fn is_infinite(self) -> bool {
        dispatch!(self.kind, T => T::from_bits(self.bits).is_infinite(), _small => self.to_f64().is_infinite())
    }
    /// Whether the sign is negative, which a zero's can be.
    #[must_use]
    pub fn is_negative(self) -> bool {
        self.kind != FloatKind::F8E8M0FNU && self.bits >> (self.kind.bits() - 1) == 1
    }
    /// Whether this is a zero of either sign.
    #[must_use]
    pub fn is_zero(self) -> bool {
        dispatch!(self.kind, T => T::from_bits(self.bits).is_zero(), _small => self.to_f64() == 0.0)
    }
    /// The number with its sign turned over.
    #[must_use]
    pub fn negated(self) -> Self {
        match self.kind.small() {
            Some(small) => match small.special {
                // Turning the bit over would give a NaN, or there is no such bit.
                Special::NanNegativeZero if self.is_zero() || self.is_nan() => self,
                _ if !small.has_sign() => self,
                _ => self.turned(),
            },
            None => self.turned(),
        }
    }
    fn turned(self) -> Self {
        Self { bits: self.bits ^ 1 << (self.kind.bits() - 1), ..self }
    }

    /// The nearest number of another format, and whether it differs from this one.
    #[must_use]
    pub fn convert(self, to: FloatKind, round: Round) -> (Self, bool) {
        let (bits, loses) = dispatch!(self.kind, F => {
            let value = F::from_bits(self.bits);
            dispatch!(to, T => bits_of(convert::<F, T>(value, round)), small => {
                let (double, loses) = convert::<F, Double>(value, round);
                let double = f64::from_bits(double.to_bits() as u64);
                let bits = small.encode(double);
                (bits.into(), loses || differs(small.decode(bits), double))
            })
        }, small => {
            let double = small.decode(self.bits as u64);
            dispatch!(to, T => bits_of(convert::<Double, T>(Double::from_bits(double.to_bits().into()), round)), target => {
                let bits = target.encode(double);
                (bits.into(), differs(target.decode(bits), double))
            })
        });
        (Self { kind: to, bits }, loses)
    }

    /// Computes with two numbers of one format, rounding to the nearest.
    #[must_use]
    pub fn compute(self, op: FloatOp, other: Self) -> Self {
        let bits = dispatch!(self.kind, T => {
            let (a, b) = (T::from_bits(self.bits), T::from_bits(other.bits));
            let result = match op {
                FloatOp::Add => a + b,
                FloatOp::Sub => a - b,
                FloatOp::Mul => a * b,
                FloatOp::Div => a / b,
                FloatOp::Rem => a.c_fmod(b),
            };
            result.value.to_bits()
        }, small => {
            // An f64 has more than twice as many digits, so rounding twice gives what once would.
            let (a, b) = (self.to_f64(), other.to_f64());
            let result = match op {
                FloatOp::Add => a + b,
                FloatOp::Sub => a - b,
                FloatOp::Mul => a * b,
                FloatOp::Div => a / b,
                FloatOp::Rem => a % b,
            };
            small.encode(result).into()
        });
        Self { kind: self.kind, bits }
    }
    /// Which is larger. `None` when one is not a number.
    #[must_use]
    pub fn compare(self, other: Self) -> Option<Ordering> {
        dispatch!(self.kind, T => T::from_bits(self.bits).partial_cmp(&T::from_bits(other.bits)),
            _small => self.to_f64().partial_cmp(&other.to_f64()))
    }
    /// The nearest number to a whole one.
    #[must_use]
    pub fn from_int(kind: FloatKind, value: &Int, signed: bool) -> Option<Self> {
        if value.width() > 127 {
            return None;
        }
        let wide =
            if signed { value.sign_extend_or_cut(128) } else { value.zero_extend_or_cut(128) };
        let wide = wide.low_u128().cast_signed();
        let bits = dispatch!(kind, T => T::from_i128(wide).value.to_bits(),
            // No small format has numbers that an f64 can't tell apart from their neighbours.
            small => small.encode(wide as f64).into());
        Some(Self { kind, bits })
    }
    /// The whole number, rounded towards zero. `None` when it doesn't fit.
    #[must_use]
    pub fn to_int(self, width: u32, signed: bool) -> Option<Int> {
        if width > 128 {
            return None;
        }
        let bits = dispatch!(self.kind, T => whole(T::from_bits(self.bits), width, signed),
            _small => whole(Double::from_bits(self.to_f64().to_bits().into()), width, signed))?;
        Some(Int::from_u128(width, bits))
    }

    /// Writes the number as MLIR does, and says whether that had to be as bits.
    #[must_use]
    pub fn text(self) -> (String, bool) {
        if !self.is_nan() && !self.is_infinite() {
            let (short, long) = self.digits();
            if self.reads_back(&short) {
                return (short, false);
            }
            if long.contains('.') {
                return (long, false);
            }
        }
        (format!("0x{:X}", self.bits), true)
    }
    /// Six digits, and as many as the format needs.
    fn digits(self) -> (String, String) {
        // The width says how many zeros may be written out before an exponent is used.
        let width = 0;
        dispatch!(self.kind, T => {
            let value = T::from_bits(self.bits);
            (format!("{value:#width$.6}"), format!("{value}"))
        }, _small => {
            let value = Double::from_bits(self.to_f64().to_bits().into());
            (format!("{value:#width$.6}"), format!("{value}"))
        })
    }
    fn reads_back(self, text: &str) -> bool {
        let bits = dispatch!(self.kind, T => T::from_str_r(text, Round::NearestTiesToEven).ok().map(|v| v.value.to_bits()),
            small => text.parse().ok().map(|v| u128::from(small.encode(v))));
        bits == Some(self.bits)
    }
}

#[allow(clippy::float_cmp)] // Equal is what is meant: whether the number was kept exactly.
fn differs(a: f64, b: f64) -> bool {
    a != b && !(a.is_nan() && b.is_nan())
}

fn bits_of<T: rustc_apfloat::Float>((value, loses): (T, bool)) -> (u128, bool) {
    (value.to_bits(), loses)
}

fn convert<F: FloatConvert<T>, T: rustc_apfloat::Float>(value: F, round: Round) -> (T, bool) {
    let mut loses = false;
    let result = value.convert_r(round, &mut loses);
    (result.value, loses)
}

fn whole<T: rustc_apfloat::Float>(value: T, width: u32, signed: bool) -> Option<u128> {
    let mut exact = false;
    let (status, bits) = if signed {
        let result = value.to_i128_r(width as usize, Round::TowardZero, &mut exact);
        (result.status, result.value.cast_unsigned())
    } else {
        let result = value.to_u128_r(width as usize, Round::TowardZero, &mut exact);
        (result.status, result.value)
    };
    (!status.contains(Status::INVALID_OP)).then_some(bits)
}

impl std::fmt::Debug for Float {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}:{}", self.text().0, self.kind.name())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Every value of the small formats, as mlir-opt 23.1.4 prints it.
    const SMALL: &str = include_str!("../tests/data/small_floats.txt");

    #[test]
    fn small_formats_print_and_read_as_in_mlir() {
        let mut count = 0;
        for line in SMALL.lines() {
            let [name, bits, text] = line.split(' ').collect::<Vec<_>>()[..] else {
                panic!("{line}")
            };
            let kind = *FloatKind::ALL.iter().find(|k| k.name() == name).unwrap();
            let value = Float::from_bits(kind, bits.parse().unwrap());
            assert_eq!(value.text().0, text, "{name} {bits}");
            if let Ok(number) = text.parse::<f64>() {
                assert_eq!(Float::from_f64(kind, number), value, "{name} {bits}");
            }
            count += 1;
        }
        assert_eq!(count, 8 * 256 + 16 + 64 + 64);
    }

    #[test]
    fn rounds_as_mlir_does() {
        // From the text that mlir-opt 23.1.4 printed for the same input.
        let cases = [
            (0.1, FloatKind::F8E4M3FNUZ, "1.015630e-01"),
            (1.0e10, FloatKind::F8E4M3FNUZ, "0x80"),
            (1.0e10, FloatKind::F8E4M3FN, "0x7F"),
            (1.0e10, FloatKind::F8E8M0FNU, "8.589930e+09"),
            (3.0, FloatKind::F8E8M0FNU, "4.000000e+00"),
            (6.0, FloatKind::F8E8M0FNU, "8.000000e+00"),
            (100.0, FloatKind::F4E2M1FN, "6.000000e+00"),
            (0.75, FloatKind::F4E2M1FN, "1.000000e+00"),
            (0.24, FloatKind::F4E2M1FN, "0.000000e+00"),
            (1.0e40, FloatKind::Tf32, "0x3FC00"),
            (-1.0e-10, FloatKind::F8E4M3FNUZ, "0.000000e+00"),
            (-1.0e-10, FloatKind::F8E4M3FN, "-0.000000e+00"),
            (0.1, FloatKind::F80, "0.100000000000000005551"),
            (0.1, FloatKind::F128, "0.100000000000000005551115123125782702"),
            (123_456_789.0, FloatKind::F32, "0x4CEB79A3"),
            (1.0e-300, FloatKind::F64, "1.000000e-300"),
            (0.1, FloatKind::F16, "9.997550e-02"),
        ];
        for (value, kind, text) in cases {
            assert_eq!(Float::from_f64(kind, value).text().0, text, "{value} {}", kind.name());
        }
    }

    #[test]
    fn keeps_what_is_not_a_number() {
        let nan = Float::from_f64(FloatKind::F64, f64::NAN);
        let to = |kind| nan.convert(kind, Round::NearestTiesToEven);
        let quiet = Float::from_bits(FloatKind::F8E5M2, 0x7E);
        assert_eq!(to(FloatKind::F8E5M2), (quiet, false));
        // This format has nothing of the kind.
        assert!(to(FloatKind::F4E2M1FN).1);
        let signalling = f64::from_bits(0x7FF0_0000_0000_0001);
        let kept = Float::from_f64(FloatKind::F64, signalling);
        assert_eq!(kept.bits(), 0x7FF0_0000_0000_0001);
        assert_eq!(kept.to_f64().to_bits(), signalling.to_bits());
    }

    #[test]
    fn converts_and_computes() {
        let two = Float::from_f64(FloatKind::F32, 2.5);
        assert_eq!(two.compute(FloatOp::Mul, two).to_f64(), 6.25);
        assert_eq!(two.to_int(8, true), Some(Int::new(8, 2)));
        assert_eq!(two.negated().to_int(8, false), None);
        assert!(!two.convert(FloatKind::F64, Round::NearestTiesToEven).1);
        let tenth = Float::from_f64(FloatKind::F64, 0.1);
        assert!(tenth.convert(FloatKind::F32, Round::NearestTiesToEven).1);
        assert_eq!(Float::from_int(FloatKind::F16, &Int::new(8, -3), true).unwrap().to_f64(), -3.0);
        assert!(Float::from_int(FloatKind::F64, &Int::new(127, 1), true).is_some());
        assert!(Float::from_int(FloatKind::F64, &Int::new(128, 1), true).is_none());
    }
}
