//! The verdicts of the document's reader, `scripts/audit/formats.py`, on files a test wrote,
//! included by `#[path]` into the tests of the sets a file holds.

use std::path::Path;

/// The reader's line on the set of each file, a set of the kind `kind`.
pub fn document_says(paths: &[String], kind: &str) -> Vec<String> {
    let script = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../scripts/audit/formats.py");
    let run = std::process::Command::new("python3")
        .arg("-I")
        .arg(script)
        .arg("--brief")
        .args(paths)
        .output()
        .expect("python3 runs the document's reader");
    assert!(run.status.success(), "{}", String::from_utf8_lossy(&run.stderr));
    let out = String::from_utf8(run.stdout).unwrap();
    let of_the_kind = |l: &&str| l.split(' ').next() == Some(kind);
    out.lines().filter(of_the_kind).map(str::to_owned).collect()
}
