//! A grid's metadata and transform (docs/formats.md §9.7 rules 4 and 5), read from its
//! bytes.

use super::*;

/// A grid's free pairs.
type Pairs = BTreeMap<String, String>;

/// The grid's metadata (docs/formats.md §9.7 rule 4): its string entries kept, but `name`
/// and those beginning `file_`.
pub(super) fn metadata(c: &mut Cursor<'_>) -> Result<Pairs, VdbError> {
    let mut extra = BTreeMap::new();
    for _ in 0..c.u32("metadata count")? {
        let key = c.string("metadata name")?;
        let kind = c.string("metadata type")?;
        let value = c.string("metadata value")?;
        if kind == b"string" && key != b"name" && !key.starts_with(b"file_") {
            extra.insert(utf8(key, "metadata name")?, utf8(value, "metadata value")?);
        }
    }
    Ok(extra)
}

/// The transform (docs/formats.md §9.7 rule 5) as brodo's 3×4 map.
pub(super) fn transform(c: &mut Cursor<'_>) -> Result<[[f64; 4]; 3], VdbError> {
    let kind = c.string("map")?;
    let mut f = |n: usize| (0..n).map(|_| c.f64("map")).collect::<Result<Vec<f64>, VdbError>>();
    let m = match kind {
        b"AffineMap" => {
            let v = f(16)?;
            let row = |r: usize| -> [f64; 4] {
                let mut out = [0.0; 4];
                for (o, x) in out.iter_mut().zip(v.iter().skip(4 * r)) {
                    *o = *x;
                }
                out
            };
            let m = [row(0), row(1), row(2), row(3)];
            let [[_, _, _, a], [_, _, _, b], [_, _, _, d], [_, _, _, one]] = m;
            if [a, b, d].iter().any(|x| x.abs().to_bits() != 0)
                || one.to_bits() != 1.0_f64.to_bits()
            {
                return Err(VdbError::Malformed("AffineMap"));
            }
            m
        }
        b"ScaleMap" | b"UniformScaleMap" => scaled(&f(15)?, [0.0; 3]),
        b"UniformScaleTranslateMap" => {
            let v = f(18)?;
            let t = three(&v, 0);
            scaled(v.get(3..).unwrap_or_default(), t)
        }
        _ => return Err(VdbError::Map(String::from_utf8_lossy(kind).into_owned())),
    };
    let [[a, b, cc, _], [d, e, g, _], [h, i, j, _], [x, y, z, _]] = m;
    let row = |p: f64, q: f64, r: f64, t: f64| [p, q, r, t - 0.5 * (p + q + r)];
    Ok([row(a, d, h, x), row(b, e, i, y), row(cc, g, j, z)])
}

fn three(v: &[f64], from: usize) -> [f64; 3] {
    let mut out = [0.0; 3];
    for (o, x) in out.iter_mut().zip(v.iter().skip(from)) {
        *o = *x;
    }
    out
}

/// OpenVDB's matrix of a scale, the first three of `fields`, and a translation `t`.
fn scaled(fields: &[f64], t: [f64; 3]) -> [[f64; 4]; 4] {
    let [sx, sy, sz] = three(fields, 0);
    let [tx, ty, tz] = t;
    [[sx, 0.0, 0.0, 0.0], [0.0, sy, 0.0, 0.0], [0.0, 0.0, sz, 0.0], [tx, ty, tz, 1.0]]
}

/// The length of each of a map's first three columns, found without overflow or underflow
/// of the squares, so that any voxel size brodo writes is read back.
pub(super) fn voxel_size(a: &[[f64; 4]; 3]) -> [f64; 3] {
    let [[a0, a1, a2, _], [b0, b1, b2, _], [c0, c1, c2, _]] = *a;
    let len = |x: f64, y: f64, z: f64| x.hypot(y).hypot(z);
    [len(a0, b0, c0), len(a1, b1, c1), len(a2, b2, c2)]
}
