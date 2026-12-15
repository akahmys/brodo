//! Format tier (TESTING.md §1) for STL: what is written reads back, binary or ASCII; what
//! the format descriptions leave open is read as `colino::stl` states; each damage is its
//! own error; damaged bytes are refused or read safely, never with a panic; and a mesh is
//! written as docs/formats.md §10 states.

#[path = "../../brodo/tests/support/scratch.rs"]
mod scratch;

use colino::error::{MeshError, ReadError, WriteError};
use colino::mesh::{Limits, Mesh};
use colino::stl::{from_bytes, to_bytes};
use proptest::prelude::*;

const ROOMY: Limits = Limits::new(1 << 20, 1 << 22, 1 << 30);

/// An error's `Debug` text: `ReadError` holds an `io::Error`, and so has no `PartialEq`.
fn debug(e: impl std::fmt::Debug) -> String {
    format!("{e:?}")
}

/// A binary STL of triangles, with a header and, unused by readers, normals of zero.
fn binary(header: &[u8; 80], triangles: &[[[f32; 3]; 3]]) -> Vec<u8> {
    let mut out = header.to_vec();
    out.extend_from_slice(&u32::try_from(triangles.len()).unwrap().to_le_bytes());
    for t in triangles {
        out.extend_from_slice(&[0_u8; 12]);
        for c in t.iter().flatten() {
            out.extend_from_slice(&c.to_le_bytes());
        }
        out.extend_from_slice(&[0, 0]);
    }
    out
}

/// An ASCII STL of triangles, in one solid, numbers as Rust writes them.
fn ascii(triangles: &[[[f64; 3]; 3]]) -> String {
    let mut out = String::from("solid test\n");
    for t in triangles {
        out.push_str("  facet normal 0 0 1\n    outer loop\n");
        for [x, y, z] in t {
            out.push_str(&format!("      vertex {x} {y} {z}\n"));
        }
        out.push_str("    endloop\n  endfacet\n");
    }
    out.push_str("endsolid test\n");
    out
}

/// A tetrahedron's four faces, outward, corner by corner.
fn tetrahedron() -> Vec<[[f32; 3]; 3]> {
    let [a, b, c, d] = [[0.0, 0.0, 0.0], [1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]];
    vec![[a, c, b], [a, b, d], [a, d, c], [b, c, d]]
}

fn corners(m: &Mesh) -> Vec<[[f64; 3]; 3]> {
    m.triangles.iter().map(|t| t.map(|i| m.vertices[usize::try_from(i).unwrap()])).collect()
}

/// `x` rounded to the nearest `f32`, as the writer rounds it.
#[expect(clippy::cast_possible_truncation, reason = "the rounding docs/formats.md §10 states")]
fn single(x: f64) -> f32 {
    x as f32
}

fn wide(t: &[[[f32; 3]; 3]]) -> Vec<[[f64; 3]; 3]> {
    t.iter().map(|t| t.map(|c| c.map(f64::from))).collect()
}

#[test]
fn a_tetrahedron_reads_back_and_welds_to_four_vertices() {
    let t = tetrahedron();
    for bytes in [binary(&[b' '; 80], &t), ascii(&wide(&t)).into_bytes()] {
        let m = from_bytes(&bytes, &ROOMY).unwrap();
        assert_eq!(corners(&m), wide(&t));
        assert_eq!(m.vertices.len(), 12);
        assert_eq!(m.unit, None);
        let w = m.welded().unwrap();
        assert_eq!(w.vertices.len(), 4);
        assert_eq!(corners(&w), wide(&t), "welding moves nothing");
    }
}

#[test]
fn a_binary_file_beginning_with_solid_is_binary() {
    let mut header = [b' '; 80];
    header[..5].copy_from_slice(b"solid");
    let m = from_bytes(&binary(&header, &tetrahedron()), &ROOMY).unwrap();
    assert_eq!(m.triangles.len(), 4);
}

#[test]
fn ascii_words_are_read_without_case_normals_optional_solids_several() {
    let text = "SOLID a b\n facet outer loop vertex 0 0 0 Vertex 1 0 0 VERTEX 0 1e0 0 endloop endfacet\n\
                EndSolid a b\nsolid\nfacet normal 0 0 -1 outer loop vertex 0 0 1 vertex 1 0 1 vertex 0 1 1 \
                endloop endfacet endsolid";
    let m = from_bytes(text.as_bytes(), &ROOMY).unwrap();
    assert_eq!(m.triangles.len(), 2);
    assert_eq!(m.vertices[2].map(f64::to_bits), [0.0, 1.0, 0.0].map(f64::to_bits));
}

/// Groups (ADR-0030): each ASCII solid is a group, named by its words joined by one space;
/// a binary file has none, whatever its header says.
#[test]
fn each_ascii_solid_is_a_group_and_binary_has_none() {
    let facet = "facet outer loop vertex 0 0 0 vertex 1 0 0 vertex 0 1 0 endloop endfacet\n";
    let text = format!(
        "solid part   one\n{facet}{facet}endsolid part one\nsolid\n{facet}endsolid\n\
         solid Lid\n{facet}endsolid\nsolid part one\n{facet}endsolid\nsolid empty\nendsolid\n"
    );
    let m = from_bytes(text.as_bytes(), &ROOMY).unwrap();
    assert_eq!(m.groups, vec![1, 1, 0, 2, 1]);
    assert_eq!(m.group_names, ["", "part one", "Lid"]);
    assert_eq!(m.check_groups(), Ok(()));
    let mut header = [b' '; 80];
    header[..10].copy_from_slice(b"solid name");
    let m = from_bytes(&binary(&header, &tetrahedron()), &ROOMY).unwrap();
    assert!(m.groups.is_empty() && m.group_names.is_empty());
}

/// A solid's name is the rest of its line (D5 of P5's review): it may hold the format's
/// words, and ends early only where the line goes on with a triangle or ends the solid.
#[test]
fn a_solids_name_is_the_rest_of_its_line() {
    let facet = "facet outer loop vertex 0 0 0 vertex 1 0 0 vertex 0 1 0 endloop endfacet";
    let names = |text: &str| from_bytes(text.as_bytes(), &ROOMY).map(|m| m.group_names);
    let text = format!(
        "solid my facet part\n{facet}\nendsolid my facet part\nsolid endsolid of it\n{facet}\nendsolid"
    );
    assert_eq!(
        names(&text).map_err(debug),
        Ok(vec![String::new(), "my facet part".into(), "endsolid of it".into()])
    );
    // On one line: the name ends before the triangle, or before the end of the solid.
    assert_eq!(
        names(&format!("solid a b {facet} endsolid a b")).map_err(debug),
        Ok(vec![String::new(), "a b".into()])
    );
    assert_eq!(names("solid empty endsolid").map(|n| n.len()).map_err(debug), Ok(0));
    // Two solids on one line, and lines ended by a lone `\r`, the old Macintosh ending
    // (the re-review of P5's fixes): each solid reads, its triangle its own.
    let both = |text: &str| {
        from_bytes(text.as_bytes(), &ROOMY).map(|m| (m.triangles.len(), m.group_names))
    };
    let two = vec![String::new(), "a".into(), "b".into()];
    assert_eq!(
        both(&format!("solid a {facet} endsolid a solid b {facet} endsolid b")).map_err(debug),
        Ok((2, two.clone()))
    );
    assert_eq!(
        both(&format!("solid a\r{facet}\rendsolid a\rsolid b\r{facet}\rendsolid b\r"))
            .map_err(debug),
        Ok((2, two.clone()))
    );
    assert_eq!(
        both(&format!("solid a\r\n{facet}\r\nendsolid a\r\nsolid b\r\n{facet}\r\nendsolid b"))
            .map_err(debug),
        Ok((2, two))
    );
    // A name on the line after solid is not a name.
    assert!(matches!(
        from_bytes(format!("solid\nname\n{facet}\nendsolid").as_bytes(), &ROOMY),
        Err(ReadError::Unexpected { expected: "endsolid", at: 1, .. })
    ));
}

#[test]
fn each_damage_to_binary_is_its_own_error() {
    let t = tetrahedron();
    let mut short = binary(&[b' '; 80], &t);
    short.pop();
    assert_eq!(
        from_bytes(&short, &ROOMY).map_err(debug),
        Err(debug(ReadError::NotStl("neither the length of a binary file nor 'solid'")))
    );
    let mut not_finite = t.clone();
    not_finite[2][1][0] = f32::NAN;
    assert_eq!(
        from_bytes(&binary(&[b' '; 80], &not_finite), &ROOMY).map_err(debug),
        Err(debug(ReadError::NotFinite(2)))
    );
    assert_eq!(
        from_bytes(&binary(&[b' '; 80], &t), &Limits::new(3, 100, 1 << 30)).map_err(debug),
        Err(debug(ReadError::TooLarge { what: "triangles", limit: 3 }))
    );
    assert_eq!(
        from_bytes(&binary(&[b' '; 80], &t), &Limits::new(100, 11, 1 << 30)).map_err(debug),
        Err(debug(ReadError::TooLarge { what: "vertices", limit: 11 }))
    );
    // Exactly at each limit, the file reads.
    let file = binary(&[b' '; 80], &t);
    let exact = Limits::new(4, 12, u64::try_from(file.len()).unwrap());
    assert_eq!(from_bytes(&file, &exact).map(|m| m.triangles.len()).map_err(debug), Ok(4));
    let tiny = ROOMY.with_bytes(83);
    assert_eq!(
        from_bytes(&binary(&[b' '; 80], &t), &tiny).map_err(debug),
        Err(debug(ReadError::TooLarge { what: "bytes", limit: 83 }))
    );
}

#[test]
fn each_damage_to_ascii_is_its_own_error() {
    let quad = "solid\nfacet outer loop vertex 0 0 0 vertex 1 0 0 vertex 1 1 0 vertex 0 1 0 endloop endfacet endsolid";
    assert_eq!(
        from_bytes(quad.as_bytes(), &ROOMY).map_err(debug),
        Err(debug(ReadError::NotATriangle { at: 3, vertices: 4 }))
    );
    for bad in ["nan", "inf", "1.0.0", "x"] {
        let text = format!(
            "solid facet outer loop vertex 0 0 {bad} vertex 1 0 0 vertex 0 1 0 endloop endfacet endsolid"
        );
        assert_eq!(
            from_bytes(text.as_bytes(), &ROOMY).map_err(debug),
            Err(debug(ReadError::BadNumber { at: 7, found: bad.to_owned() }))
        );
    }
    // Cut short, the text's end is the place after its last word, the twelfth.
    let cut = "solid facet outer loop vertex 0 0 0 vertex 1 0 0";
    assert_eq!(
        from_bytes(cut.as_bytes(), &ROOMY).map_err(debug),
        Err(debug(ReadError::Unexpected { expected: "endloop", at: 12, found: String::new() }))
    );
    let after = "solid\nendsolid trailing words";
    assert!(from_bytes(after.as_bytes(), &ROOMY).is_ok(), "a name may follow endsolid");
    // The words after endsolid, to the end of its line, are its name, whatever they are.
    let named = "solid facet outer loop vertex 0 0 0 vertex 1 0 0 vertex 0 1 0 endloop endfacet endsolid x facet";
    assert_eq!(
        from_bytes(named.as_bytes(), &ROOMY).map(|m| m.triangles.len()).map_err(debug),
        Ok(1)
    );
    assert_eq!(
        from_bytes(&[b's', b'o', b'l', b'i', b'd', 0xff], &ROOMY).map_err(debug),
        Err(debug(ReadError::NotText))
    );
}

#[test]
fn welding_joins_zeros_of_either_sign_and_refuses_a_bad_index() {
    let m = Mesh::new(vec![[0.0, 1.0, 2.0], [-0.0, 1.0, 2.0], [3.0, 4.0, 5.0]], vec![[0, 1, 2]])
        .with_unit(None);
    let w = m.welded().unwrap();
    assert_eq!(w.vertices.len(), 2);
    assert_eq!(w.triangles, vec![[0, 0, 1]]);
    let bad = m.with_triangles(vec![[0, 1, 3]]);
    assert_eq!(bad.welded(), Err(MeshError::BadIndex { triangle: 0, index: 3 }));
}

/// Coordinates from a small set, zeros of both signs among them, so that welding finds
/// equal positions.
fn coordinate() -> impl Strategy<Value = f32> {
    prop_oneof![Just(0.0_f32), Just(-0.0), Just(1.0), Just(-2.5), Just(1e-7), Just(3.25e5)]
}

fn triangle() -> impl Strategy<Value = [[f32; 3]; 3]> {
    [
        [coordinate(), coordinate(), coordinate()],
        [coordinate(), coordinate(), coordinate()],
        [coordinate(), coordinate(), coordinate()],
    ]
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(256))]

    #[test]
    fn written_triangles_read_back_and_weld_by_position(
        t in prop::collection::vec(triangle(), 0..40),
        as_text in any::<bool>(),
    ) {
        let bytes = if as_text { ascii(&wide(&t)).into_bytes() } else { binary(&[b' '; 80], &t) };
        let m = from_bytes(&bytes, &ROOMY).unwrap();
        let got = corners(&m);
        // Zeros keep their sign through binary and ASCII alike: compare bits.
        let bits = |c: &[[[f64; 3]; 3]]| c.iter().flatten().flatten().map(|x| x.to_bits()).collect::<Vec<_>>();
        prop_assert_eq!(bits(&got), bits(&wide(&t)));
        let w = m.welded().unwrap();
        let distinct: std::collections::BTreeSet<[u64; 3]> =
            m.vertices.iter().map(|p| p.map(|c| (c + 0.0).to_bits())).collect();
        prop_assert_eq!(w.vertices.len(), distinct.len());
        prop_assert_eq!(w.triangles.len(), m.triangles.len());
    }

    /// A mesh of any triangles over its vertices, written and read back, gives each
    /// triangle's corners, rounded to `f32`, in their order.
    #[test]
    fn a_written_mesh_reads_back_corner_by_corner(
        vertices in prop::collection::vec([-1e6_f64..1e6, -1e6_f64..1e6, -1e6_f64..1e6], 1..30),
        picks in prop::collection::vec([any::<prop::sample::Index>(), any::<prop::sample::Index>(), any::<prop::sample::Index>()],
            0..40,
        ),
    ) {
        let triangles: Vec<[u32; 3]> = picks
            .iter()
            .map(|t| t.map(|i| u32::try_from(i.index(vertices.len())).unwrap()))
            .collect();
        let mesh = Mesh::new(vertices, triangles);
        let back = from_bytes(&to_bytes(&mesh).unwrap(), &ROOMY).unwrap();
        let rounded = |c: Vec<[[f64; 3]; 3]>| {
            c.iter().flatten().flatten().map(|x| single(*x).to_bits()).collect::<Vec<_>>()
        };
        let read = corners(&back).iter().flatten().flatten().map(|x| {
            let single = single(*x);
            prop_assert_eq!(f64::from(single).to_bits(), x.to_bits());
            Ok(single.to_bits())
        }).collect::<Result<Vec<_>, TestCaseError>>()?;
        prop_assert_eq!(read, rounded(corners(&mesh)));
    }

    #[test]
    fn damaged_bytes_are_refused_or_read_safely(
        t in prop::collection::vec(triangle(), 1..8),
        as_text in any::<bool>(),
        changes in prop::collection::vec((any::<prop::sample::Index>(), any::<u8>()), 1..6),
        cut in prop::option::of(any::<prop::sample::Index>()),
    ) {
        let mut bytes = if as_text { ascii(&wide(&t)).into_bytes() } else { binary(&[b' '; 80], &t) };
        // Text is damaged with the characters it is made of, so that most damage reaches its
        // words rather than stopping at UTF-8.
        const TEXT: &[u8] = b"0123456789.-+eE solidfacetnormaloutervrxp\n\t";
        for (at, b) in changes {
            let i = at.index(bytes.len());
            bytes[i] = if as_text { TEXT[usize::from(b) % TEXT.len()] } else { b };
        }
        let keep = cut.map_or(bytes.len(), |c| c.index(bytes.len() + 1));
        if let Ok(m) = from_bytes(&bytes[..keep], &ROOMY) {
            let n = m.vertices.len();
            prop_assert!(m.triangles.iter().flatten().all(|i| usize::try_from(*i).unwrap() < n));
            prop_assert!(m.vertices.iter().flatten().all(|c| c.is_finite()));
            prop_assert!(m.welded().is_ok());
        }
    }
}

/// An ASCII file counts its triangles against the limit as it reads them.
#[test]
fn an_ascii_file_holds_to_the_triangle_limit() {
    let t: Vec<[[f64; 3]; 3]> = tetrahedron().iter().map(|f| f.map(|p| p.map(f64::from))).collect();
    let text = ascii(&t);
    let limits = |triangles| ROOMY.with_triangles(triangles);
    assert_eq!(
        from_bytes(text.as_bytes(), &limits(4)).map(|m| m.triangles.len()).map_err(debug),
        Ok(4)
    );
    assert_eq!(
        from_bytes(text.as_bytes(), &limits(3)).map_err(debug),
        Err(debug(ReadError::TooLarge { what: "triangles", limit: 3 }))
    );
}

/// A file at a path reads as its bytes do; one longer than the limit is refused by its
/// length, and a file not there by the error opening it gave.
#[test]
fn a_file_at_a_path_reads_as_its_bytes() {
    let bytes = binary(&[b' '; 80], &tetrahedron());
    let path = scratch::dir().join("tetrahedron.stl");
    std::fs::write(&path, &bytes).unwrap();
    let read = colino::stl::read(&path, &ROOMY).unwrap();
    assert_eq!(corners(&read), corners(&from_bytes(&bytes, &ROOMY).unwrap()));
    let length = u64::try_from(bytes.len()).unwrap();
    assert!(colino::stl::read(&path, &ROOMY.with_bytes(length)).is_ok());
    let short = colino::stl::read(&path, &ROOMY.with_bytes(length - 1));
    assert!(matches!(short, Err(ReadError::TooLarge { what: "bytes", .. })), "{short:?}");
    let absent = colino::stl::read(&path.with_extension("absent"), &ROOMY);
    assert!(
        matches!(&absent, Err(ReadError::Io(e)) if e.kind() == std::io::ErrorKind::NotFound),
        "{absent:?}"
    );
}

/// A file reporting no length, as a device does, is refused by the bytes read: no more
/// than the limit and one byte are read.
#[cfg(unix)]
#[test]
fn a_device_longer_than_the_limit_is_refused_by_the_bytes_read() {
    let zero = colino::stl::read(std::path::Path::new("/dev/zero"), &ROOMY.with_bytes(1024));
    assert!(matches!(zero, Err(ReadError::TooLarge { what: "bytes", limit: 1024 })), "{zero:?}");
}

/// A triangle's 134 bytes, worked out by hand from docs/formats.md §10 (TESTING.md T8): the
/// header's text and zeros, a count of 1, the normal +z of corners counter-clockwise seen
/// from above, the corners, a zero attribute.
#[test]
fn a_triangle_is_written_as_the_format_states() {
    let mesh = Mesh::new(vec![[0.0; 3], [3.0, 0.0, 0.0], [0.0, 4.0, 0.0]], vec![[0, 1, 2]]);
    let mut expected = b"binary STL written by colino".to_vec();
    expected.resize(80, 0);
    expected.extend_from_slice(&[1, 0, 0, 0]);
    for x in [0.0_f32, 0.0, 1.0, 0.0, 0.0, 0.0, 3.0, 0.0, 0.0, 0.0, 4.0, 0.0] {
        expected.extend_from_slice(&x.to_le_bytes());
    }
    expected.extend_from_slice(&[0, 0]);
    let bytes = to_bytes(&mesh).unwrap();
    assert_eq!(bytes, expected);
    assert!(!bytes.starts_with(b"solid"));
    assert_eq!(colino::any::format_of(&bytes), colino::any::Format::Stl);
    let none = to_bytes(&Mesh::new(Vec::new(), Vec::new())).unwrap();
    assert_eq!((none.len(), &none[80..]), (84, &[0_u8; 4][..]));
}

/// Normals by the right-hand rule, unit, and zero for a triangle with no area; a unit and
/// groups are not written.
#[test]
fn normals_follow_the_right_hand_rule_and_nothing_else_is_written() {
    let o = [0.0; 3];
    let v = vec![o, [1.0, 0.0, 0.0], [0.0, 0.0, 1.0], [2.0, 0.0, 0.0], [0.0, 1.0, 1.0]];
    let mesh = Mesh::new(v, vec![[0, 1, 2], [0, 1, 3], [0, 1, 4]]);
    // Compared by bits, so that a zero's sign counts too.
    let normal = |bytes: &[u8], t: usize| -> [u32; 3] {
        let at = 84 + 50 * t;
        [0, 1, 2].map(|k| u32::from_le_bytes(bytes[at + 4 * k..at + 4 * k + 4].try_into().unwrap()))
    };
    let bytes = to_bytes(&mesh).unwrap();
    let bits = |v: [f32; 3]| v.map(f32::to_bits);
    assert_eq!(normal(&bytes, 0), bits([0.0, -1.0, 0.0]), "x then z: -y");
    assert_eq!(normal(&bytes, 1), bits([0.0; 3]), "no area: zero");
    let s = std::f32::consts::FRAC_1_SQRT_2;
    assert_eq!(normal(&bytes, 2), bits([0.0, -s, s]), "x then (0, 1, 1)");
    let named = mesh
        .clone()
        .with_unit(Some("millimeter".to_owned()))
        .with_groups(vec![1, 1, 2], vec![String::new(), "a".to_owned(), "b".to_owned()]);
    assert_eq!(to_bytes(&named).unwrap(), bytes);
}

/// Coordinates round to the nearest `f32`, ties to even; the range ends at the largest
/// finite `f32` and the greatest `f64` rounding to it, half an ulp above less one `f64` ulp,
/// past which a vertex is refused; so are one not finite and a bad index.
#[test]
fn coordinates_round_to_f32_and_beyond_its_range_are_refused() {
    let tie = 1.0 + 2f64.powi(-24);
    let max = f64::from(f32::MAX);
    let last = max + 2f64.powi(103) - 2f64.powi(75);
    let first_out = max + 2f64.powi(103);
    let mesh =
        |x: f64| Mesh::new(vec![[x, 0.0, 0.0], [1.0, 0.0, 0.0], [0.0, 1.0, 0.0]], vec![[1, 2, 0]]);
    let corner = |x: f64| {
        let back = from_bytes(&to_bytes(&mesh(x)).unwrap(), &ROOMY).unwrap();
        corners(&back)[0][2][0].to_bits()
    };
    assert_eq!(corner(tie), 1.0_f64.to_bits(), "a tie to even");
    assert_eq!(
        corner(1.0 + 3.0 * 2f64.powi(-24)),
        (1.0 + 2f64.powi(-22)).to_bits(),
        "a tie to even, up"
    );
    assert_eq!(corner(max), max.to_bits());
    assert_eq!(corner(last), max.to_bits());
    assert_eq!(corner(-last), (-max).to_bits());
    for x in [first_out, -first_out, f64::NAN, f64::INFINITY] {
        assert_eq!(
            to_bytes(&mesh(x)).map_err(debug),
            Err(debug(WriteError::NotFinite { vertex: 0 })),
            "{x}"
        );
    }
    let bad = Mesh::new(vec![[0.0; 3]], vec![[0, 0, 1]]);
    assert_eq!(
        to_bytes(&bad).map_err(debug),
        Err(debug(WriteError::Mesh(MeshError::BadIndex { triangle: 0, index: 1 })))
    );
}

/// A file written at a path holds the bytes `to_bytes` gives, replacing one there whole; one
/// in a directory not there is refused by the error writing it gave.
#[test]
fn a_mesh_written_at_a_path_holds_its_bytes() {
    let mesh = Mesh::new(vec![[0.0; 3], [1.0, 0.0, 0.0], [0.0, 1.0, 0.0]], vec![[0, 1, 2]]);
    let path = scratch::dir().join("written.stl");
    colino::stl::write(&path, &mesh).unwrap();
    assert_eq!(std::fs::read(&path).unwrap(), to_bytes(&mesh).unwrap());
    let absent = colino::stl::write(&path.join("absent").join("x.stl"), &mesh);
    assert!(matches!(&absent, Err(WriteError::Io(_))), "{absent:?}");
    // The file is replaced whole, not written in place: a link to the old one keeps its
    // bytes, and no hidden file is left (ADR-0055's amendment of 2026-12-15).
    let old = scratch::dir().join("old.stl");
    let _first_run = std::fs::remove_file(&old);
    std::fs::hard_link(&path, &old).unwrap();
    let other = Mesh::new(vec![[0.0; 3], [2.0, 0.0, 0.0], [0.0, 2.0, 0.0]], vec![[0, 1, 2]]);
    colino::stl::write(&path, &other).unwrap();
    assert_eq!(std::fs::read(&path).unwrap(), to_bytes(&other).unwrap());
    assert_eq!(std::fs::read(&old).unwrap(), to_bytes(&mesh).unwrap());
    let left = std::fs::read_dir(scratch::dir()).unwrap().count();
    assert_eq!(left, 2, "only the file and its old link");
}
