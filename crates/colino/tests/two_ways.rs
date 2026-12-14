//! Integration tier (TESTING.md §1, T16): each of colino's readers, and `any`, reads a file
//! at a path as it reads its bytes, giving the same mesh or the same refusal, at the edges
//! of each of the limits both take.

#[path = "../../brodo/tests/support/edges.rs"]
mod edges;
#[path = "../../brodo/tests/support/scratch.rs"]
mod scratch;

use std::path::{Path, PathBuf};

use colino::error::ReadError;
use colino::mesh::{Limits, Mesh};
use edges::edges;

const ROOMY: Limits = Limits::new(1 << 20, 1 << 20, 1 << 30);

/// A reader at a path, and of bytes.
type Reader =
    (fn(&Path, &Limits) -> Result<Mesh, ReadError>, fn(&[u8], &Limits) -> Result<Mesh, ReadError>);

const STL: Reader = (colino::stl::read, colino::stl::from_bytes);
const OBJ: Reader = (colino::obj::read, colino::obj::from_bytes);
const THREEMF: Reader = (colino::threemf::read, colino::threemf::from_bytes);
const ANY: Reader = (colino::any::read, colino::any::from_bytes);

const ASCII_STL: &str = "solid one\nfacet normal 0 0 1\nouter loop\nvertex 0 0 0\nvertex 1 0 0\n\
vertex 0 1 0\nendloop\nendfacet\nfacet normal 0 0 1\nouter loop\nvertex 1 0 0\nvertex 1 1 0\n\
vertex 0 1 0\nendloop\nendfacet\nendsolid one\n";
const OBJ_TEXT: &str = "v 0 0 0\nv 1 0 0\nv 1 1 0\nv 0 1 0\nf 1 2 3 4\nf -4 -2 -1\n";

fn seed(name: &str) -> Vec<u8> {
    std::fs::read(PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/data").join(name)).unwrap()
}

/// Two triangles as binary STL.
fn binary_stl() -> Vec<u8> {
    let mesh = Mesh::new(
        vec![[0.0, 0.0, 0.0], [1.0, 0.0, 0.0], [1.0, 1.0, 0.0], [0.0, 1.0, 0.0]],
        vec![[0, 1, 2], [0, 2, 3]],
    );
    colino::stl::to_bytes(&mesh).unwrap()
}

/// Each file, with its format's reader and `any`'s.
fn cases() -> Vec<(&'static str, Vec<u8>, Reader)> {
    vec![
        ("binary STL", binary_stl(), STL),
        ("ASCII STL", ASCII_STL.into(), STL),
        ("OBJ", OBJ_TEXT.into(), OBJ),
        ("stored 3MF", seed("threemf_seed_stored.3mf"), THREEMF),
        ("deflated 3MF", seed("threemf_seed_deflated.3mf"), THREEMF),
    ]
}

/// A limit set to a value, the others roomy.
type Set = fn(u64) -> Limits;

/// Each limit, by its name, set to a value with the others roomy.
const LIMITS: [(&str, Set); 3] = [
    ("triangles", |n| ROOMY.with_triangles(n)),
    ("vertices", |n| ROOMY.with_vertices(n)),
    ("bytes", |n| ROOMY.with_bytes(n)),
];

#[test]
fn a_mesh_file_at_a_path_reads_as_its_bytes_at_each_limits_edges() {
    let dir = scratch::dir();
    for (name, bytes, own) in cases() {
        let path = dir.join("file");
        std::fs::write(&path, &bytes).unwrap();
        let len = u64::try_from(bytes.len()).unwrap();
        for (reader, (at_path, whole)) in [("own", own), ("any", ANY)] {
            for (limit, set) in LIMITS {
                let a = |n: u64| at_path(&path, &set(n));
                let b = |n: u64| whole(&bytes, &set(n));
                for n in edges(len, &[&|n| a(n).is_ok(), &|n| b(n).is_ok()]) {
                    let case = format!("{name}, {reader}, {limit} {n}");
                    match (a(n), b(n)) {
                        (Ok(a), Ok(b)) => assert_eq!(a, b, "{case}"),
                        (Err(a), Err(b)) => {
                            assert_eq!(format!("{a:?}"), format!("{b:?}"), "{case}")
                        }
                        (a, b) => panic!("{case}: {:?} at a path, {:?} as bytes", a.err(), b.err()),
                    }
                }
            }
        }
    }
}
