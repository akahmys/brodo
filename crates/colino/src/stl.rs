//! STL, binary and ASCII (ARCHITECTURE.md §5.1), after the Library of Congress's format
//! descriptions fdd000505 and fdd000506. This module parses untrusted bytes: it is listed
//! in `UNTRUSTED_INPUT`, indexes nothing (CODING.md Rule 3), and is fuzzed (TESTING.md T6).
//!
//! Binary: an 80-byte header, a little-endian `u32` triangle count, and 50 bytes a
//! triangle: twelve little-endian `f32`s, a normal and three vertices, then a 2-byte
//! attribute. ASCII: `solid`, an optional name, then per triangle `facet`, optionally
//! `normal` n n n, `outer`
//! `loop` and three `vertex` x y z, `endloop` `endfacet`; then `endsolid` and an optional
//! name; a file
//! may hold several solids. Words are compared without case and separated by any ASCII
//! whitespace; numbers are read as Rust reads an `f64` and must be finite.
//!
//! What the descriptions leave open is decided so: a file whose length its count gives,
//! 84 + 50 × n bytes, is binary even when it begins with `solid`, as binary files may;
//! otherwise it must be ASCII. Normals and attribute bytes are read and not used: a normal
//! follows from the vertices, and the two colour conventions for the attribute cannot be
//! told apart. Each triangle's corners are vertices of their own; `Mesh::welded` joins
//! equal ones.
//!
//! A name is the rest of its line, after `solid` or `endsolid`, its words joined by one
//! space: it may hold the format's own words. A line ends at `\n`, `\r\n` or a lone `\r`.
//! On `solid`'s line, a name ends before a `facet` the line goes on with `normal` or
//! `outer`, and before an `endsolid` that ends the line; on `endsolid`'s, before a `solid`;
//! so that solids written on one line read.
//!
//! Groups (ADR-0030): in ASCII, each solid is a group, named by its name after `solid`; a
//! binary file's triangles are all in group 0.
//!
//! Writing is binary alone, its bytes docs/formats.md §10's (ADR-0064): written from
//! trusted values, it does not parse.

use std::path::Path;

use crate::distance::{cross, length, sub};
use crate::error::{MeshError, ReadError, WriteError};
use crate::mesh::{Grouping, Limits, Mesh};

const HEADER: usize = 80;
const RECORD: usize = 50;

/// The written header's text, zero bytes after it up to 80: not `solid`, which would mark
/// ASCII, and no date or path, so that the same mesh gives the same bytes.
const WRITTEN: &[u8] = b"binary STL written by colino";

/// Reads a binary or ASCII STL file at `path`, of no more than `limits.bytes`, as
/// `from_bytes` reads its bytes: a longer file is refused by its length before any of it is
/// read, and no more than the limit and one byte are read.
pub fn read(path: &Path, limits: &Limits) -> Result<Mesh, ReadError> {
    from_bytes(&limits.read_file(path)?, limits)
}

/// Reads a binary or ASCII STL file's bytes.
pub fn from_bytes(bytes: &[u8], limits: &Limits) -> Result<Mesh, ReadError> {
    limits.check_bytes(u64::try_from(bytes.len()).unwrap_or(u64::MAX))?;
    match binary_count(bytes) {
        Some(n) => read_binary(bytes, n, limits),
        None => read_ascii(bytes, limits),
    }
}

/// The triangle count, when the bytes are as long as a binary file of it is.
fn binary_count(bytes: &[u8]) -> Option<u64> {
    let count = bytes.get(HEADER..HEADER + 4)?;
    let n = u64::from(u32::from_le_bytes(count.try_into().ok()?));
    let len = u64::try_from(bytes.len()).ok()?;
    (n.checked_mul(50)?.checked_add(84)? == len).then_some(n)
}

fn check(limits: &Limits, triangles: u64) -> Result<(), ReadError> {
    if triangles > limits.triangles {
        return Err(ReadError::TooLarge { what: "triangles", limit: limits.triangles });
    }
    if triangles.saturating_mul(3) > limits.vertices {
        return Err(ReadError::TooLarge { what: "vertices", limit: limits.vertices });
    }
    Ok(())
}

/// Each triangle's three corners as three new vertices.
fn push(mesh: &mut Mesh, corners: [[f64; 3]; 3]) -> Result<(), ReadError> {
    let first = u32::try_from(mesh.vertices.len())
        .map_err(|_| ReadError::TooLarge { what: "vertices", limit: u64::from(u32::MAX) })?;
    let ids = [0, 1, 2].map(|k| first.checked_add(k));
    let [Some(a), Some(b), Some(c)] = ids else {
        return Err(ReadError::TooLarge { what: "vertices", limit: u64::from(u32::MAX) });
    };
    mesh.vertices.extend(corners);
    mesh.triangles.push([a, b, c]);
    Ok(())
}

fn read_binary(bytes: &[u8], n: u64, limits: &Limits) -> Result<Mesh, ReadError> {
    // The count is checked against the length first, so it allocates for what is there.
    check(limits, n)?;
    let records = bytes.get(HEADER + 4..).ok_or(ReadError::NotStl("no triangles"))?;
    let mut mesh = Mesh::default();
    for (i, record) in (0..).zip(records.as_chunks::<RECORD>().0) {
        let mut floats =
            record.as_chunks::<4>().0.iter().map(|b| f64::from(f32::from_le_bytes(*b)));
        // The normal is not used.
        floats.by_ref().take(3).for_each(drop);
        let mut corners = [[0.0; 3]; 3];
        for corner in &mut corners {
            for c in corner.iter_mut() {
                *c = floats.next().ok_or(ReadError::NotStl("short triangle"))?;
            }
        }
        if corners.iter().flatten().any(|c| !c.is_finite()) {
            return Err(ReadError::NotFinite(i));
        }
        push(&mut mesh, corners)?;
    }
    Ok(mesh)
}

/// A word: its number from 0, the line it is on, from 0, and its text.
type Word<'a> = (usize, usize, &'a str);

/// The words of a text, numbered from 0, each with its line, read ahead as far as asked.
struct Words<'a, I: Iterator<Item = Word<'a>>> {
    words: I,
    ahead: std::collections::VecDeque<Word<'a>>,
    /// The line of the word taken last.
    line: usize,
    /// How many words have been read from the text: once it ends, the place after its last.
    read: usize,
}

impl<'a, I: Iterator<Item = Word<'a>>> Words<'a, I> {
    /// The word `n` places ahead, not taken.
    fn peek(&mut self, n: usize) -> Option<Word<'a>> {
        while self.ahead.len() <= n {
            let w = self.pull()?;
            self.ahead.push_back(w);
        }
        self.ahead.get(n).copied()
    }

    /// The text's next word, counted as read.
    fn pull(&mut self) -> Option<Word<'a>> {
        let w = self.words.next()?;
        self.read = w.0 + 1;
        Some(w)
    }

    /// Takes the next word.
    fn advance(&mut self) -> Option<(usize, &'a str)> {
        let (at, line, w) = self.ahead.pop_front().or_else(|| self.pull())?;
        self.line = line;
        Some((at, w))
    }

    /// Takes the next word, refused as `Unexpected` at the text's end, the place after its
    /// last word.
    fn next(&mut self, expected: &'static str) -> Result<(usize, &'a str), ReadError> {
        match self.advance() {
            Some(word) => Ok(word),
            None => Err(ReadError::Unexpected { expected, at: self.read, found: String::new() }),
        }
    }

    /// Takes the next word, which must be `keyword`.
    fn keyword(&mut self, keyword: &'static str) -> Result<usize, ReadError> {
        let (at, w) = self.next(keyword)?;
        if w.eq_ignore_ascii_case(keyword) {
            Ok(at)
        } else {
            Err(ReadError::Unexpected { expected: keyword, at, found: w.to_owned() })
        }
    }

    /// Whether the next word is `keyword`, taking it if so.
    fn take_if(&mut self, keyword: &str) -> bool {
        let is = self.peek(0).is_some_and(|(_, _, w)| w.eq_ignore_ascii_case(keyword));
        if is {
            self.advance();
        }
        is
    }

    fn number(&mut self) -> Result<f64, ReadError> {
        let (at, w) = self.next("a number")?;
        w.parse::<f64>()
            .ok()
            .filter(|x| x.is_finite())
            .ok_or_else(|| ReadError::BadNumber { at, found: w.to_owned() })
    }

    /// Takes a name: the rest of the line of the word taken last, joined by one space. A
    /// solid's name ends before a `facet` its line goes on with `normal` or `outer`, and
    /// before an `endsolid` that ends its line; an `endsolid`'s before a `solid`; so that
    /// solids written on one line read.
    fn name(&mut self, solid: bool) -> String {
        let line = self.line;
        let mut name = Vec::new();
        while let Some((_, l, w)) = self.peek(0)
            && l == line
        {
            let after = self.peek(1).filter(|(_, l, _)| *l == line).map(|(_, _, w)| w);
            let is = |a: &str, b: &str| a.eq_ignore_ascii_case(b);
            let facet = is(w, "facet") && after.is_some_and(|a| is(a, "normal") || is(a, "outer"));
            let ends = if solid {
                facet || (is(w, "endsolid") && after.is_none())
            } else {
                is(w, "solid")
            };
            if ends {
                break;
            }
            name.push(w);
            self.advance();
        }
        name.join(" ")
    }
}

/// The words of `text`, each with its line.
fn words(text: &str) -> Words<'_, impl Iterator<Item = Word<'_>>> {
    // A line ends at `\n`, `\r\n` or a lone `\r`, the old Macintosh ending.
    let words = text
        .split(['\n', '\r'])
        .enumerate()
        .flat_map(|(line, l)| l.split_ascii_whitespace().map(move |w| (line, w)));
    let words = words.enumerate().map(|(at, (line, w))| (at, line, w));
    Words { words, ahead: std::collections::VecDeque::new(), line: 0, read: 0 }
}

fn read_ascii(bytes: &[u8], limits: &Limits) -> Result<Mesh, ReadError> {
    // Looked for in the bytes first, so that a damaged binary file is not taken for text.
    let start = bytes.iter().position(|b| !b.is_ascii_whitespace()).unwrap_or(bytes.len());
    let solid = bytes.get(start..start + 5).is_some_and(|w| w.eq_ignore_ascii_case(b"solid"));
    if !solid {
        return Err(ReadError::NotStl("neither the length of a binary file nor 'solid'"));
    }
    let text = std::str::from_utf8(bytes).map_err(|_| ReadError::NotText)?;
    let mut words = words(text);
    let mut mesh = Mesh::default();
    let mut triangles = 0_u64;
    let mut grouping = Grouping::default();
    while words.take_if("solid") {
        let name = words.name(true);
        let before = mesh.triangles.len();
        while words.take_if("facet") {
            if words.take_if("normal") {
                for _ in 0..3 {
                    words.number()?;
                }
            }
            words.keyword("outer")?;
            let at = words.keyword("loop")?;
            let [a, b, c] = corners(&mut words, at)?;
            words.keyword("endfacet")?;
            triangles += 1;
            check(limits, triangles)?;
            push(&mut mesh, [a, b, c])?;
        }
        words.keyword("endsolid")?;
        words.name(false);
        grouping.take(&name, mesh.triangles.len() - before);
    }
    match words.advance() {
        None => {
            grouping.into(&mut mesh);
            Ok(mesh)
        }
        Some((at, w)) => {
            Err(ReadError::Unexpected { expected: "solid or the end", at, found: w.to_owned() })
        }
    }
}

/// The corners of the loop begun at word `at`, to its `endloop`, refused as `NotATriangle`
/// unless they are three. Those past the third are counted, not kept.
fn corners<'a, I: Iterator<Item = Word<'a>>>(
    words: &mut Words<'a, I>,
    at: usize,
) -> Result<[[f64; 3]; 3], ReadError> {
    let (mut kept, mut vertices) = (Vec::with_capacity(3), 0);
    while words.take_if("vertex") {
        let corner = [words.number()?, words.number()?, words.number()?];
        if vertices < 3 {
            kept.push(corner);
        }
        vertices += 1;
    }
    words.keyword("endloop")?;
    match (&kept[..], vertices) {
        (&[a, b, c], 3) => Ok([a, b, c]),
        _ => Err(ReadError::NotATriangle { at, vertices }),
    }
}

/// `mesh` as binary STL, docs/formats.md §10: each triangle's normal by the right-hand rule
/// from its corners, and its corners, each rounded to the nearest `f32`. STL holds no unit
/// and no groups, so neither is written.
///
/// Refused as `Mesh(BadIndex)` when a triangle names a vertex the mesh does not hold, as
/// `TooManyTriangles` beyond a `u32`'s count, and as `NotFinite` when a corner's
/// coordinate is not finite, or is beyond `f32`'s range once rounded.
pub fn to_bytes(mesh: &Mesh) -> Result<Vec<u8>, WriteError> {
    let count = u32::try_from(mesh.triangles.len()).map_err(|_| WriteError::TooManyTriangles)?;
    let mut out = Vec::with_capacity(HEADER + 4 + RECORD * mesh.triangles.len());
    out.extend(WRITTEN.iter().copied().chain(std::iter::repeat(0)).take(HEADER));
    out.extend_from_slice(&count.to_le_bytes());
    for (triangle, ids) in mesh.triangles.iter().enumerate() {
        let mut corners = [[0.0; 3]; 3];
        for (corner, &index) in corners.iter_mut().zip(ids) {
            let vertex = usize::try_from(index).ok().and_then(|i| mesh.vertices.get(i));
            *corner = *vertex.ok_or(MeshError::BadIndex { triangle, index })?;
            if corner.iter().any(|c| !single(*c).is_finite()) {
                return Err(WriteError::NotFinite { vertex: index });
            }
        }
        let [a, b, c] = corners;
        for value in normal(a, b, c).into_iter().chain(a).chain(b).chain(c) {
            out.extend_from_slice(&single(value).to_le_bytes());
        }
        out.extend_from_slice(&0_u16.to_le_bytes());
    }
    Ok(out)
}

/// Writes `mesh` as binary STL to a file at `path`, the bytes `to_bytes` gives, replacing
/// it whole as brodo's writers do: to a hidden file beside it, renamed over it, so that a
/// write that fails leaves the old file (ADR-0055).
pub fn write(path: &Path, mesh: &Mesh) -> Result<(), WriteError> {
    let bytes = to_bytes(mesh)?;
    brodo::cache::replace_file(path, |out| {
        Ok::<(), WriteError>(std::io::Write::write_all(out, &bytes)?)
    })
}

/// `x` rounded to the nearest `f32`, ties to even; beyond its range, an infinity.
#[expect(clippy::cast_possible_truncation, reason = "STL holds f32 (docs/formats.md §10)")]
fn single(x: f64) -> f32 {
    x as f32
}

/// The unit normal of the triangle `a`, `b`, `c` by the right-hand rule, worked in `f64`;
/// zero if it has no area.
fn normal(a: [f64; 3], b: [f64; 3], c: [f64; 3]) -> [f64; 3] {
    let n = cross(sub(b, a), sub(c, a));
    let length = length(n);
    if length > 0.0 { n.map(|x| x / length) } else { [0.0; 3] }
}
