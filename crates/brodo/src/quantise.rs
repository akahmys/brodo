//! An archive's quantised leaf values (docs/formats.md §8.5, ADR-0016): each scalar as an
//! IEEE 754 binary16, byte-shuffled, or as 8 bits over its component's range across the
//! grid's leaf values. This module reads untrusted bytes, a chunk's codes and a grid's
//! ranges: it is listed in `UNTRUSTED_INPUT` and indexes nothing (CODING.md Rule 3).

use std::sync::OnceLock;

use rayon::prelude::*;
use zerocopy::FromBytes;
use zerocopy::little_endian::{F32, F64};

use crate::field::ValueType;

/// The scalar a floating value type is made of.
#[derive(Debug, Clone, Copy)]
pub(crate) enum Scalar {
    F32,
    F64,
}

/// A floating value type, the only kind quantised: its scalar and how many a value holds.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Kind {
    scalar: Scalar,
    components: usize,
}

impl Kind {
    /// The kind of the value type of code `value_type`, if it is a floating one.
    pub(crate) fn of(value_type: u32) -> Option<Self> {
        let (scalar, components) = match ValueType::from_code(value_type)? {
            ValueType::F32 => (Scalar::F32, 1),
            ValueType::F64 => (Scalar::F64, 1),
            ValueType::F32x3 => (Scalar::F32, 3),
            ValueType::F64x3 => (Scalar::F64, 3),
            ValueType::U8 | ValueType::U32 => return None,
        };
        Some(Self { scalar, components })
    }

    /// The components a value holds, each with a range under 8 bits.
    pub(crate) fn components(self) -> usize {
        self.components
    }

    fn scalar_size(self) -> usize {
        match self.scalar {
            Scalar::F32 => 4,
            Scalar::F64 => 8,
        }
    }
}

/// A component's least and greatest value over a grid's leaf values.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Range {
    lo: f64,
    hi: f64,
}

/// Bytes a range: two `f64`.
pub(crate) const RANGE: usize = 16;

/// How a grid's leaf chunks hold its values, other than exact.
#[derive(Debug, Clone)]
pub(crate) enum Quantised {
    Binary16,
    EightBit(Vec<Range>),
}

impl Quantised {
    /// The length a leaf chunk of `raw` bytes of the frozen buffer encodes to.
    pub(crate) fn encoded_len(&self, kind: Kind, raw: usize) -> Option<usize> {
        let size = kind.scalar_size();
        let scalars = raw.is_multiple_of(size).then_some(raw / size)?;
        match self {
            Self::Binary16 => scalars.checked_mul(2),
            Self::EightBit(_) => Some(scalars),
        }
    }
}

/// Calls `f` on each scalar of `bytes`, values of `kind`, in order; false if `bytes` are
/// not whole scalars.
fn each(kind: Kind, bytes: &[u8], mut f: impl FnMut(f64)) -> bool {
    match kind.scalar {
        Scalar::F32 => <[F32]>::ref_from_bytes(bytes)
            .map(|xs| xs.iter().for_each(|x| f(f64::from(x.get()))))
            .is_ok(),
        Scalar::F64 => {
            <[F64]>::ref_from_bytes(bytes).map(|xs| xs.iter().for_each(|x| f(x.get()))).is_ok()
        }
    }
}

/// Each component's range over the leaf chunks `pieces`, values of `kind`: the first least
/// and greatest in order, so that the same bytes give the same ranges, signed zeros too.
/// Each piece's are found in parallel and folded in the pieces' order, an extreme replaced
/// only by one strictly beyond it, so that the first is kept whatever the threads. `None`
/// if a scalar is a NaN or an infinity, or a range is wider than an `f64` holds.
pub(crate) fn ranges(kind: Kind, pieces: &[&[u8]]) -> Option<Vec<Range>> {
    let none = vec![Range { lo: f64::INFINITY, hi: f64::NEG_INFINITY }; kind.components];
    let each_piece: Vec<_> =
        pieces.par_iter().map(|piece| piece_ranges(kind, piece, none.clone())).collect();
    let mut r = none;
    for p in each_piece {
        for (c, d) in r.iter_mut().zip(p?) {
            widen(c, d.lo);
            widen(c, d.hi);
        }
    }
    for c in &mut r {
        if c.lo > c.hi {
            *c = Range { lo: 0.0, hi: 0.0 };
        }
    }
    r.iter().all(|c| (c.hi - c.lo).is_finite()).then_some(r)
}

/// `r` widened over one leaf chunk `piece`, its first scalar the first component's; `None`
/// if a scalar is not finite or `piece` is not whole scalars.
fn piece_ranges(kind: Kind, piece: &[u8], mut r: Vec<Range>) -> Option<Vec<Range>> {
    let (mut k, mut finite) = (0, true);
    let whole = each(kind, piece, |x| {
        finite &= x.is_finite();
        if let Some(c) = r.get_mut(k % kind.components) {
            widen(c, x);
        }
        k += 1;
    });
    (whole && finite).then_some(r)
}

/// `c` taking `x` as its least or greatest where `x` lies strictly beyond it.
fn widen(c: &mut Range, x: f64) {
    if x < c.lo {
        c.lo = x;
    }
    if x > c.hi {
        c.hi = x;
    }
}

/// The ranges' bytes, as they follow a chunk table.
pub(crate) fn range_bytes(r: &[Range]) -> Vec<u8> {
    r.iter().flat_map(|c| [c.lo.to_le_bytes(), c.hi.to_le_bytes()]).flatten().collect()
}

/// The ranges of `components` components in `bytes`, each finite, ordered and of a finite
/// width; `None` otherwise, or if `bytes` hold other than that many.
pub(crate) fn read_ranges(bytes: &[u8], components: usize) -> Option<Vec<Range>> {
    let xs = <[F64]>::ref_from_bytes(bytes).ok()?;
    if xs.len() != components.checked_mul(2)? {
        return None;
    }
    let r: Vec<_> =
        xs.as_chunks::<2>().0.iter().map(|[lo, hi]| Range { lo: lo.get(), hi: hi.get() }).collect();
    let valid = |c: &Range| c.lo.is_finite() && c.lo <= c.hi && (c.hi - c.lo).is_finite();
    r.iter().all(valid).then_some(r)
}

/// The leaf chunk `piece`, values of `kind`, encoded; `None` if a scalar is one the
/// encoding cannot hold.
pub(crate) fn encode(q: &Quantised, kind: Kind, piece: &[u8]) -> Option<Vec<u8>> {
    let mut held = true;
    match q {
        Quantised::Binary16 => {
            let mut codes = Vec::new();
            let whole = each(kind, piece, |x| match to_binary16(x) {
                Some(h) => codes.push(h),
                None => held = false,
            });
            // Shuffled: every code's low byte, then every code's high byte.
            let mut out = Vec::with_capacity(2 * codes.len());
            out.extend(codes.iter().map(|h| h.to_le_bytes()).map(|[low, _]| low));
            out.extend(codes.iter().map(|h| h.to_le_bytes()).map(|[_, high]| high));
            (whole && held).then_some(out)
        }
        Quantised::EightBit(r) => {
            let mut out = Vec::new();
            let mut at = r.iter().cycle();
            let whole = each(kind, piece, |x| match at.next() {
                Some(c) if x.is_finite() => out.push(to_eight_bits(x, *c)),
                Some(_) | None => held = false,
            });
            (whole && held).then_some(out)
        }
    }
}

/// `x` within `c` as 8 bits: (x − lo) / (hi − lo) × 255 rounded half away from zero, 0
/// where the range is one value.
fn to_eight_bits(x: f64, c: Range) -> u8 {
    let width = c.hi - c.lo;
    if width == 0.0 {
        return 0;
    }
    let q = ((x - c.lo) / width * 255.0).round().clamp(0.0, 255.0);
    #[expect(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        reason = "q is clamped to 0..=255 and whole"
    )]
    let q = q as u8;
    q
}

/// The largest finite binary16.
const BINARY16_MAX: f64 = 65504.0;

/// `x` as the IEEE 754 binary16 nearest it, ties to even, as its code; `None` for a NaN or
/// a value beyond ±65504. Worked from `x`'s bits: its significand shifted to the binary16
/// binade's, the bits shifted out rounding it.
fn to_binary16(x: f64) -> Option<u16> {
    if x.is_nan() || x.abs() > BINARY16_MAX {
        return None;
    }
    let bits = x.to_bits();
    let sign = if x.is_sign_negative() { 0x8000 } else { 0 };
    let biased = i32::try_from((bits >> 52) & 0x7ff).ok()?;
    if biased == 0 {
        // Zero, or an f64 subnormal, far below binary16's least subnormal, 2^-24.
        return Some(sign);
    }
    let m = (bits & ((1 << 52) - 1)) | (1 << 52);
    // x = m × 2^(e − 52); its binade's, the subnormals sharing the least normal one, -14.
    let e = biased - 1023;
    let binade = e.max(-14);
    // r = x / 2^(binade − 10), rounded: m shifted right by 42 + (binade − e).
    let shift = u32::try_from(42 + (binade - e)).ok()?;
    let r = if shift > 54 {
        // x below a quarter of 2^-24: rounds to zero.
        0
    } else {
        let (q, rest) = (m >> shift, m & ((1 << shift) - 1));
        let half = 1 << (shift - 1);
        q + u64::from(rest > half || (rest == half && q & 1 == 1))
    };
    // (binade + 14) << 10 plus r: a subnormal for binade -14 and r < 1024, and r = 2048
    // carries into the next binade; at most 65504's code, x being at most 65504.
    Some(sign | ((u16::try_from(binade + 14).ok()? << 10) + u16::try_from(r).ok()?))
}

/// The value of binary16 code `h`, which an `f32` holds exactly.
fn from_binary16(h: u16) -> f32 {
    let (e, m) = (i32::from(h >> 10 & 31), f32::from(h & 1023));
    let a = match e {
        0 => m * 2f32.powi(-24),
        31 if m == 0.0 => f32::INFINITY,
        31 => f32::NAN,
        _ => (1024.0 + m) * 2f32.powi(e - 25),
    };
    if h & 0x8000 == 0 { a } else { -a }
}

/// Every binary16 code's value, made once a process.
fn binary16_values() -> &'static [f32] {
    static VALUES: OnceLock<Vec<f32>> = OnceLock::new();
    VALUES.get_or_init(|| (0..=u16::MAX).map(from_binary16).collect())
}

/// Restores the leaf chunk `codes`, encoded by `q`, into `room`, values of `kind`; false
/// if their lengths disagree.
pub(crate) fn restore(q: &Quantised, kind: Kind, codes: &[u8], room: &mut [u8]) -> bool {
    match q {
        Quantised::Binary16 => {
            let values = binary16_values();
            let Some((low, high)) = codes.split_at_checked(codes.len() / 2) else {
                return false;
            };
            // A `u16` indexes one of the table's 65 536 values: the fallback is never taken.
            let value = |(l, h): (&u8, &u8)| {
                values.get(usize::from(u16::from_le_bytes([*l, *h]))).copied().unwrap_or(f32::NAN)
            };
            let pairs = low.iter().zip(high);
            match kind.scalar {
                Scalar::F32 => fill(room, low.len(), pairs.map(value).map(F32::new)),
                Scalar::F64 => {
                    fill(room, low.len(), pairs.map(value).map(|x| F64::new(f64::from(x))))
                }
            }
        }
        Quantised::EightBit(r) => {
            let steps: Vec<[f64; 256]> = r.iter().map(|c| steps(*c)).collect();
            // A `u8` indexes one of a component's 256 steps, and a grid has a component at
            // least, so the cycle never ends: the fallback is never taken.
            let mut at = steps.iter().cycle();
            let mut value = move |q: &u8| {
                at.next().and_then(|s| s.get(usize::from(*q))).copied().unwrap_or(f64::NAN)
            };
            match kind.scalar {
                Scalar::F32 => {
                    fill(room, codes.len(), codes.iter().map(|q| F32::new(narrow(value(q)))))
                }
                Scalar::F64 => fill(room, codes.len(), codes.iter().map(|q| F64::new(value(q)))),
            }
        }
    }
}

/// Each 8-bit code's value over `c`: lo + q × ((hi − lo) / 255).
fn steps(c: Range) -> [f64; 256] {
    let mut s = [0.0; 256];
    for (q, v) in (0..=u8::MAX).zip(&mut s) {
        *v = c.lo + f64::from(q) * ((c.hi - c.lo) / 255.0);
    }
    s
}

/// `x` rounded to the nearest `f32`.
fn narrow(x: f64) -> f32 {
    #[expect(
        clippy::cast_possible_truncation,
        reason = "rounding to the nearest f32 is the encoding's"
    )]
    let y = x as f32;
    y
}

/// Writes `n` scalars from `xs` over `room`; false unless `room` holds exactly `n`.
fn fill<T: FromBytes + zerocopy::IntoBytes + zerocopy::KnownLayout + zerocopy::Unaligned>(
    room: &mut [u8],
    n: usize,
    xs: impl Iterator<Item = T>,
) -> bool {
    match <[T]>::mut_from_bytes(room) {
        Ok(out) if out.len() == n => {
            out.iter_mut().zip(xs).for_each(|(o, x)| *o = x);
            true
        }
        Ok(_) | Err(_) => false,
    }
}

#[cfg(test)]
mod tests;
