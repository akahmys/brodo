//! Checking output (ARCHITECTURE.md §6.1, ADR-0018): a slice of a scalar field drawn as an
//! image and encoded as PNG, for a person or an agent to look at (TESTING.md T8).
//!
//! One voxel is one pixel. A leaf voxel takes its value's colour; a tile's voxel its
//! value's colour with every fourth diagonal darkened; the background a flat grey, since it
//! holds no stored value; a value that is not a number magenta. The colour range is the
//! caller's, never inferred, so the same input always gives the same image and the same
//! PNG bytes.

use std::io::Write;
use std::path::Path;

use crate::accessor::ValueAccessor;
use crate::error::SliceError;
use crate::field::{Field, Value};
use crate::topology::{Location, Topology};
pub use crate::tree::Axis;
use crate::tree::Coord;

/// Where to cut and what to draw: the plane, and the inclusive range of its two other
/// coordinates (u, v). The image's top row is the largest v. Perpendicular to x, u is y and
/// v is z; to y, u is x and v is z; to z, u is x and v is y.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub struct Slice {
    /// The axis the plane is perpendicular to.
    pub axis: Axis,
    /// The plane's coordinate along that axis.
    pub position: i32,
    /// The smallest u and v drawn.
    pub min: [i32; 2],
    /// The largest u and v drawn.
    pub max: [i32; 2],
}

impl Slice {
    /// The plane perpendicular to `axis` at `position`, drawn from `min` to `max` in its
    /// other two coordinates, u and v.
    pub fn new(axis: Axis, position: i32, min: [i32; 2], max: [i32; 2]) -> Slice {
        Slice { axis, position, min, max }
    }

    fn voxel(&self, u: i32, v: i32) -> Coord {
        match self.axis {
            Axis::X => [self.position, u, v],
            Axis::Y => [u, self.position, v],
            Axis::Z => [u, v, self.position],
        }
    }
}

/// How values become colours; the range is always given.
#[derive(Debug, Clone, Copy, PartialEq)]
#[non_exhaustive]
pub enum ColorMap {
    /// For signed distances: blue below zero, white at zero, red above, saturated at
    /// ±`limit`; the zero contour drawn in black.
    Diverging {
        /// The magnitude drawn at full colour.
        limit: f64,
    },
    /// For other scalars: dark at `min`, light at `max`, clamped beyond.
    Sequential {
        /// The value drawn darkest.
        min: f64,
        /// The value drawn lightest.
        max: f64,
    },
}

impl ColorMap {
    /// Whether the range draws anything: a finite positive `limit`, or finite `min` and
    /// `max` with `min` below `max`. Any other range divides by zero or by a NaN and paints
    /// in no colour of its own.
    fn check(self) -> Result<(), SliceError> {
        let usable = match self {
            ColorMap::Diverging { limit } => limit.is_finite() && limit > 0.0,
            ColorMap::Sequential { min, max } => min.is_finite() && max.is_finite() && min < max,
        };
        if usable { Ok(()) } else { Err(SliceError::BadColorMap(self)) }
    }
}

/// An image: rows from the top, four bytes per pixel (red, green, blue, alpha).
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub struct Image {
    /// Pixels per row.
    pub width: u32,
    /// Rows.
    pub height: u32,
    /// `width × height × 4` bytes.
    pub rgba: Vec<u8>,
}

impl Image {
    /// An image of `width × height` pixels from its RGBA bytes, rows from the top.
    pub fn new(width: u32, height: u32, rgba: Vec<u8>) -> Image {
        Image { width, height, rgba }
    }
}

const BACKGROUND: [u8; 3] = [128, 128, 128];
const NOT_A_NUMBER: [u8; 3] = [255, 0, 255];
const CONTOUR: [u8; 3] = [0, 0, 0];
const BLUE: [f64; 3] = [59.0, 76.0, 192.0];
const WHITE: [f64; 3] = [247.0, 247.0, 247.0];
const RED: [f64; 3] = [180.0, 4.0, 38.0];
const DARK: [f64; 3] = [68.0, 1.0, 84.0];
const MIDDLE: [f64; 3] = [33.0, 145.0, 140.0];
const LIGHT: [f64; 3] = [253.0, 231.0, 37.0];

/// The colour a fraction `t` of the way from `a` to `b`, rounded.
#[expect(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    reason = "rounded within 0..=255"
)]
fn lerp(a: [f64; 3], b: [f64; 3], t: f64) -> [u8; 3] {
    [0, 1, 2].map(|k| (a[k] + (b[k] - a[k]) * t).round().clamp(0.0, 255.0) as u8)
}

fn color(map: ColorMap, v: f64) -> [u8; 3] {
    if v.is_nan() {
        return NOT_A_NUMBER;
    }
    match map {
        ColorMap::Diverging { limit } => {
            let t = (v / limit).clamp(-1.0, 1.0);
            if t < 0.0 { lerp(WHITE, BLUE, -t) } else { lerp(WHITE, RED, t) }
        }
        ColorMap::Sequential { min, max } => {
            // A range wider than an f64 holds is taken by halves, which keep its every
            // value finite; any other by its width, so that a narrow one loses nothing.
            let t = if (max - min).is_finite() {
                (v - min) / (max - min)
            } else {
                (v * 0.5 - min * 0.5) / (max * 0.5 - min * 0.5)
            };
            let t = t.clamp(0.0, 1.0);
            if t < 0.5 { lerp(DARK, MIDDLE, 2.0 * t) } else { lerp(MIDDLE, LIGHT, 2.0 * t - 1.0) }
        }
    }
}

/// What a pixel shows before the contour is drawn.
#[derive(Debug, Clone, Copy)]
enum Pixel {
    Value(f64),
    Tile(f64),
    Background,
}

/// Draws a slice of `f`; `T` is a scalar, read as `f64`.
pub fn render<T: Value + Into<f64>>(
    t: &Topology,
    f: &Field<T>,
    slice: Slice,
    map: ColorMap,
) -> Result<Image, SliceError> {
    map.check()?;
    let side = |k: usize| {
        let n = i64::from(slice.max[k]) - i64::from(slice.min[k]) + 1;
        if n <= 0 {
            return Err(SliceError::EmptyRange);
        }
        u32::try_from(n).map_err(|_| SliceError::TooLarge)
    };
    let (width, height) = (side(0)?, side(1)?);
    let mut acc = ValueAccessor::new(t, f)?;
    let count =
        usize::try_from(u64::from(width) * u64::from(height)).map_err(|_| SliceError::TooLarge)?;
    let mut pixels = Vec::new();
    pixels.try_reserve_exact(count).map_err(|_| SliceError::TooLarge)?;
    for v in (slice.min[1]..=slice.max[1]).rev() {
        for u in slice.min[0]..=slice.max[0] {
            let voxel = slice.voxel(u, v);
            pixels.push(match acc.locate(voxel) {
                Location::Leaf(_) => Pixel::Value(acc.get(voxel).into()),
                Location::Tile(..) => Pixel::Tile(acc.get(voxel).into()),
                Location::Background => Pixel::Background,
            });
        }
    }
    let w = width as usize;
    let mut rgba = Vec::new();
    let bytes = pixels.len().checked_mul(4).ok_or(SliceError::TooLarge)?;
    rgba.try_reserve_exact(bytes).map_err(|_| SliceError::TooLarge)?;
    for (i, p) in pixels.iter().enumerate() {
        let (row, col) = (i / w, i % w);
        let rgb = match *p {
            Pixel::Background => BACKGROUND,
            Pixel::Value(_) | Pixel::Tile(_) if on_contour(map, &pixels, i, w) => CONTOUR,
            Pixel::Value(x) => color(map, x),
            Pixel::Tile(x) if (row + col).is_multiple_of(4) => color(map, x).map(|c| c / 2 + c / 8),
            Pixel::Tile(x) => color(map, x),
        };
        rgba.extend_from_slice(&rgb);
        rgba.push(255);
    }
    Ok(Image { width, height, rgba })
}

/// Whether a pixel, a leaf's voxel or a tile's, lies on the zero contour of a diverging
/// map: its value and a neighbour's (left, right, up or down) differ in sign, and its value
/// is the one nearer zero, so the line is one pixel wide and unbroken, two where both are as
/// near, across leaves and tiles alike.
fn on_contour(map: ColorMap, pixels: &[Pixel], i: usize, w: usize) -> bool {
    let (ColorMap::Diverging { .. }, Some(Pixel::Value(x) | Pixel::Tile(x))) = (map, pixels.get(i))
    else {
        return false;
    };
    let left =
        if i.is_multiple_of(w) { None } else { i.checked_sub(1).and_then(|j| pixels.get(j)) };
    let right = if (i + 1).is_multiple_of(w) { None } else { pixels.get(i + 1) };
    let up = i.checked_sub(w).and_then(|j| pixels.get(j));
    [left, right, up, pixels.get(i + w)].into_iter().flatten().any(|n| match *n {
        Pixel::Value(y) | Pixel::Tile(y) => (*x < 0.0) != (y < 0.0) && x.abs() <= y.abs(),
        Pixel::Background => false,
    })
}

/// An image's bytes as PNG: 8-bit RGBA, with fixed compression and filtering, so that the
/// same image always gives the same bytes.
pub fn to_bytes(image: &Image) -> Result<Vec<u8>, SliceError> {
    let mut out = Vec::new();
    let mut encoder = png::Encoder::new(&mut out, image.width, image.height);
    encoder.set_color(png::ColorType::Rgba);
    encoder.set_depth(png::BitDepth::Eight);
    encoder.set_compression(png::Compression::Balanced);
    encoder.set_filter(png::Filter::Adaptive);
    let refused = |e: png::EncodingError| SliceError::Encode(std::io::Error::other(e));
    let mut writer = encoder.write_header().map_err(refused)?;
    writer.write_image_data(&image.rgba).map_err(refused)?;
    writer.finish().map_err(refused)?;
    Ok(out)
}

/// Writes an image as PNG at `path`, the bytes `to_bytes` makes, to a hidden file beside
/// `path` renamed over it, as `cache::write` writes (ARCHITECTURE.md §4.7). An image the
/// encoder refuses is refused before the file is made.
pub fn write(path: &Path, image: &Image) -> Result<(), SliceError> {
    let bytes = to_bytes(image)?;
    crate::cache::write::replace_file(path, |out| out.write_all(&bytes).map_err(SliceError::Io))
}

#[cfg(test)]
mod tests;
