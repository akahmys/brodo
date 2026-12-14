//! Integration tier (TESTING.md §1): every public function in `pentola` that takes a
//! topology and a field refuses a field of another topology, whatever the topology holds:
//! on an empty one as on one with leaves (ARCHITECTURE.md §4.2, ADR-0014, ADR-0063).

use brodo::field::Field;
use brodo::topology::Topology;
use pentola::analysis::{Connectivity, euler, flood_fill, label};
use pentola::morphology::{Morphology, dilate_values, erode_values};

/// A topology with one leaf, and one with none.
fn topologies() -> [Topology; 2] {
    let empty = Topology::new();
    let mut e = empty.edit();
    e.activate([0, 0, 0]).unwrap();
    [e.commit().unwrap().0, Topology::new()]
}

/// The calls, each by its name, on topology `t` with field `f` of another.
fn refusals(t: &Topology, f: &Field<f32>) -> Vec<(&'static str, String)> {
    let conn = Connectivity::Six;
    let meets = |x: f32| x < 0.0;
    let mut out = vec![
        ("label", format!("{:?}", label(t, f, meets, conn).err())),
        ("flood_fill", format!("{:?}", flood_fill(t, f, meets, conn, [0, 0, 0]).err())),
        ("euler", format!("{:?}", euler(t, f, meets, conn).err())),
    ];
    for k in [0, 1] {
        out.push((
            "dilate_values",
            format!("{:?}", dilate_values(t, f, &Morphology::new(conn, k)).err()),
        ));
        out.push((
            "erode_values",
            format!("{:?}", erode_values(t, f, &Morphology::new(conn, k)).err()),
        ));
    }
    out
}

#[test]
fn every_pentola_function_taking_a_field_refuses_one_of_another_topology() {
    let [one, none] = topologies();
    let [again, _] = topologies();
    for (t, other) in [(&one, &none), (&none, &one), (&one, &again)] {
        let f = Field::new(other, -1.0_f32);
        for (name, refused) in refusals(t, &f) {
            assert!(refused.contains("StaleField"), "{name}: {refused}");
        }
    }
}
