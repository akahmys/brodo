use super::*;

/// Binary16 rounds to nearest, ties to even, at a subnormal, a normal and the top of
/// the range, and refuses beyond it.
#[test]
fn binary16_rounds_to_nearest_ties_to_even() {
    assert_eq!(to_binary16(1.0), Some(0x3c00));
    assert_eq!(to_binary16(-2.0), Some(0xc000));
    assert_eq!(to_binary16(-0.0), Some(0x8000));
    // 1 + 2⁻¹¹ is halfway between 1 and 1 + 2⁻¹⁰: to the even, 1.
    assert_eq!(to_binary16(1.0 + 2f64.powi(-11)), Some(0x3c00));
    assert_eq!(to_binary16(1.0 + 3.0 * 2f64.powi(-11)), Some(0x3c02));
    assert_eq!(to_binary16(2f64.powi(-24)), Some(1));
    assert_eq!(to_binary16(2f64.powi(-25)), Some(0), "a tie to the even zero");
    assert_eq!(to_binary16(65504.0), Some(0x7bff));
    assert_eq!(to_binary16(65504.5), None);
    assert_eq!(to_binary16(f64::NAN), None);
    for h in (0..0x7c00).step_by(97).chain([0x3ff, 0x400, 0x7bff]) {
        assert_eq!(to_binary16(f64::from(from_binary16(h))), Some(h), "{h:#06x}");
    }
}

/// `to_binary16` as it was first written, by division in `f64`: a scale by a power of
/// two and a rounding, each exact, so that it holds the promise of docs/formats.md
/// §8.5 by construction.
fn binary16_by_division(x: f64) -> Option<u16> {
    let a = x.abs();
    if a.is_nan() || a > BINARY16_MAX {
        return None;
    }
    let sign = if x.is_sign_negative() { 0x8000 } else { 0 };
    let e = if a < 2f64.powi(-14) {
        -14
    } else {
        i32::try_from((a.to_bits() >> 52) & 0x7ff).unwrap() - 1023
    };
    #[expect(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        reason = "a is below 2^(e + 1), so r is whole and in 0..=2048"
    )]
    let r = (a / 2f64.powi(e - 10)).round_ties_even() as u16;
    Some(sign | ((u16::try_from(e + 14).unwrap() << 10) + r))
}

/// The scalars binary16's rounding turns on: every code's value, each halfway between
/// two codes, and their nearest `f32` and `f64` on either side, of both signs, with
/// values beyond the range and far below its least subnormal.
fn rounding_cases() -> Vec<f64> {
    let mut xs = vec![f64::MIN_POSITIVE, f64::from_bits(1), 2f64.powi(-26), 1e-300];
    xs.extend([65504.0, 65519.0, 65520.0, 65536.0, f64::MAX, f64::INFINITY]);
    for h in 0..0x7bff_u16 {
        let (v, w) = (f64::from(from_binary16(h)), f64::from(from_binary16(h + 1)));
        for x in [v, (v + w) / 2.0] {
            xs.extend([x, f64::from_bits(x.to_bits() + 1)]);
            xs.extend((x > 0.0).then(|| f64::from_bits(x.to_bits() - 1)));
            #[expect(clippy::cast_possible_truncation, reason = "the f32 nearest x")]
            let y = x as f32;
            xs.extend([y.next_up(), y.next_down()].map(f64::from));
        }
    }
    let negatives: Vec<f64> = xs.iter().map(|x| -x).collect();
    xs.extend(negatives);
    xs
}

/// Binary16 by bits gives the code division gives at every scalar its rounding turns
/// on, an `f32`'s or an `f64`'s (docs/formats.md §8.5).
#[test]
fn binary16_by_bits_rounds_as_division_does() {
    let cases = rounding_cases();
    assert!(cases.len() > 300_000, "{} cases", cases.len());
    for x in cases {
        assert_eq!(to_binary16(x), binary16_by_division(x), "{x:e} ({:#018x})", x.to_bits());
    }
}

/// Binary16 codes read as their values: the infinities, a NaN, and negatives by the
/// sign bit, zero too.
#[test]
fn binary16_codes_read_as_their_values() {
    assert_eq!(from_binary16(0x7c00).to_bits(), f32::INFINITY.to_bits());
    assert_eq!(from_binary16(0xfc00).to_bits(), f32::NEG_INFINITY.to_bits());
    assert!(from_binary16(0x7e00).is_nan());
    assert!(from_binary16(0x7c01).is_nan());
    assert_eq!(from_binary16(0xc000).to_bits(), (-2.0_f32).to_bits());
    assert_eq!(from_binary16(0x8000).to_bits(), (-0.0_f32).to_bits());
}

/// The four floating value types have a kind, of their scalar and components; no other
/// type has one.
#[test]
fn the_floating_types_alone_have_a_kind() {
    for (code, size, components) in [
        (ValueType::F32.code(), 4, 1),
        (ValueType::F64.code(), 8, 1),
        (ValueType::F32x3.code(), 4, 3),
        (ValueType::F64x3.code(), 8, 3),
    ] {
        let k = Kind::of(code).unwrap();
        assert_eq!((k.scalar_size(), k.components()), (size, components), "type {code}");
    }
    assert!(Kind::of(ValueType::U8.code()).is_none());
}

fn scalars(xs: &[f64]) -> Vec<u8> {
    xs.iter().flat_map(|x| x.to_le_bytes()).collect()
}

/// A range keeps the first least and greatest in order, so that +0 after -0 leaves it
/// at -0 and -0 after +0 at +0; a NaN, an infinity and a piece of other than whole
/// scalars are refused.
#[test]
fn a_range_keeps_the_first_extremes_and_refuses_what_is_not_finite() {
    let kind = Kind { scalar: Scalar::F64, components: 1 };
    let bits = |bytes: &[u8]| {
        ranges(kind, &[bytes])
            .map(|r| r.iter().map(|c| [c.lo.to_bits(), c.hi.to_bits()]).collect::<Vec<_>>())
    };
    let zero = |x: f64| Some(vec![[x.to_bits(); 2]]);
    assert_eq!(bits(&scalars(&[-0.0, 0.0])), zero(-0.0));
    assert_eq!(bits(&scalars(&[0.0, -0.0])), zero(0.0));
    assert_eq!(bits(&scalars(&[1.0, f64::NAN, 2.0])), None);
    assert_eq!(bits(&scalars(&[1.0, f64::INFINITY])), None);
    assert_eq!(bits(&scalars(&[1.0, 2.0])[..9]), None);
}

/// Ranges over many pieces are those over the pieces' bytes as one: the first least
/// and greatest across pieces too, each piece's first scalar its first component's,
/// and a NaN in any piece refused.
#[test]
fn ranges_over_pieces_are_those_over_their_bytes_together() {
    let one = Kind { scalar: Scalar::F64, components: 1 };
    let bits = |kind: Kind, pieces: &[&[u8]]| {
        ranges(kind, pieces)
            .map(|r| r.iter().map(|c| [c.lo.to_bits(), c.hi.to_bits()]).collect::<Vec<_>>())
    };
    let [neg, pos] = [scalars(&[-0.0]), scalars(&[0.0])];
    assert_eq!(bits(one, &[&neg, &pos]), Some(vec![[(-0.0_f64).to_bits(); 2]]));
    assert_eq!(bits(one, &[&pos, &neg]), Some(vec![[0.0_f64.to_bits(); 2]]));
    assert_eq!(bits(one, &[&pos, &scalars(&[f64::NAN])]), None);
    let three = Kind { scalar: Scalar::F64, components: 3 };
    let xs: Vec<f64> = (0..3 * 700).map(|i| f64::from((i * 7919 % 1013) - 500) * 0.25).collect();
    let all = scalars(&xs);
    let pieces: Vec<&[u8]> = all.chunks(3 * 8 * 50).collect();
    assert!(pieces.len() > 10);
    assert_eq!(bits(three, &pieces), bits(three, &[&all]));
    let r = ranges(three, &pieces).unwrap();
    for (c, k) in r.iter().zip(0..) {
        let mine = xs.iter().skip(k).step_by(3);
        let lo = mine.clone().copied().fold(f64::INFINITY, f64::min);
        let hi = mine.copied().fold(f64::NEG_INFINITY, f64::max);
        assert_eq!([c.lo, c.hi].map(f64::to_bits), [lo, hi].map(f64::to_bits), "component {k}");
    }
}

/// Ranges read are of a finite width: from -f64::MAX to f64::MAX is refused, and a
/// range of one value at f64::MAX is not.
#[test]
fn ranges_read_are_of_a_finite_width() {
    assert!(read_ranges(&scalars(&[-f64::MAX, f64::MAX]), 1).is_none());
    assert!(read_ranges(&scalars(&[f64::MAX, f64::MAX]), 1).is_some());
    assert!(read_ranges(&scalars(&[-1.0, 2.0]), 1).is_some());
}

/// Eight bits refuse a scalar that is not finite and a piece of other than whole
/// scalars.
#[test]
fn eight_bits_refuse_what_they_cannot_hold() {
    let kind = Kind { scalar: Scalar::F64, components: 1 };
    let q = Quantised::EightBit(vec![Range { lo: -1.0, hi: 1.0 }]);
    assert!(encode(&q, kind, &scalars(&[0.5, 1.0])).is_some());
    assert!(encode(&q, kind, &scalars(&[0.5, f64::NAN])).is_none());
    assert!(encode(&q, kind, &scalars(&[f64::INFINITY])).is_none());
    assert!(encode(&q, kind, &scalars(&[0.5, 1.0])[..9]).is_none());
}

/// A chunk restores only into room for exactly its scalars.
#[test]
fn a_chunk_restores_only_into_room_for_its_scalars() {
    for (scalar, size) in [(Scalar::F32, 4), (Scalar::F64, 8)] {
        let kind = Kind { scalar, components: 1 };
        for q in [Quantised::Binary16, Quantised::EightBit(vec![Range { lo: 0.0, hi: 1.0 }])] {
            let codes = encode(&q, kind, &vec![0; 2 * size]).unwrap();
            assert!(restore(&q, kind, &codes, &mut vec![0; 2 * size]), "{q:?}");
            assert!(!restore(&q, kind, &codes, &mut vec![0; 3 * size]), "{q:?}");
            assert!(!restore(&q, kind, &codes, &mut vec![0; size]), "{q:?}");
        }
    }
}

/// Eight bits restore within a 510th of the range, the ends exactly.
#[test]
fn eight_bits_restore_within_half_a_step() {
    let kind = Kind { scalar: Scalar::F64, components: 1 };
    let xs = [-3.0_f64, 0.1, 2.0, 5.0];
    let bytes: Vec<u8> = xs.iter().flat_map(|x| x.to_le_bytes()).collect();
    let r = ranges(kind, &[bytes.as_slice()]).unwrap();
    let q = Quantised::EightBit(r);
    let codes = encode(&q, kind, &bytes).unwrap();
    assert_eq!(codes.first(), Some(&0));
    assert_eq!(codes.last(), Some(&255));
    let mut room = vec![0; bytes.len()];
    assert!(restore(&q, kind, &codes, &mut room));
    for (x, y) in xs.iter().zip(room.as_chunks::<8>().0) {
        let y = f64::from_le_bytes(*y);
        assert!((x - y).abs() <= 8.0 / 510.0 * (1.0 + 1e-12), "{x} came back as {y}");
    }
}
