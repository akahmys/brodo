//! Fuzzes `vdb::from_bytes`, with and without a grid named, the reader of OpenVDB files
//! (`crates/brodo/src/vdb_read.rs` and `vdb_read/`), and reads of each grid it accepts, of
//! every value type, at the shared probes: no input may panic (TESTING.md T6), and a file
//! read whole reads each of its names as the grids of that name it read.
//! The limit keeps what a file may make within the fuzzer's memory (ADR-0047).

#![no_main]

use brodo::Limits;
use brodo::field::{AnyField, Field, Value};
use brodo::topology::Topology;
use brodo::vdb::{Options, from_bytes};
use libfuzzer_sys::fuzz_target;

#[path = "shared/probes.rs"]
mod probes;
use probes::PROBES;

const LIMIT: u64 = 1 << 26;

/// Reads `field` on `topology` at the shared probes.
fn probe<T: Value>(topology: &Topology, field: &Field<T>) {
    for v in PROBES {
        let _value = field.value_at(topology, v);
    }
}

fuzz_target!(|data: &[u8]| {
    let _unnamed = from_bytes(data, &Options::new("m", Limits::new(LIMIT)).with_name(""));
    if let Ok(file) = from_bytes(data, &Options::new("m", Limits::new(LIMIT))) {
        for g in &file.grids {
            let name = &g.meta.name;
            let named = from_bytes(data, &Options::new("m", Limits::new(LIMIT)).with_name(name))
                .expect("a name read is read");
            let of_name = file.grids.iter().filter(|n| &n.meta.name == name).count();
            assert_eq!(named.grids.len(), of_name);
            assert!(named.skipped.iter().all(|s| s == name));
        }
        for g in &file.grids {
            match &g.field {
                AnyField::F32(f) => probe(&g.topology, f),
                AnyField::F64(f) => probe(&g.topology, f),
                AnyField::U8(f) => probe(&g.topology, f),
                AnyField::U32(f) => probe(&g.topology, f),
                AnyField::F32x3(f) => probe(&g.topology, f),
                AnyField::F64x3(f) => probe(&g.topology, f),
                _ => {}
            }
        }
    }
});
